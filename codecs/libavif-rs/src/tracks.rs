// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/read.c.

//! The tracks in a `moov` box and their sample tables.
//!
//! The messages in the diagnostics are those of the C code. After an error, a track has
//! what was read before, like in C.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use crate::avif::dimensions_too_large;
use crate::boxes::{self, codec_type, parse_box, Properties, References};
use crate::diag::Diagnostics;
use crate::read::TrackMeta;
use crate::stream::{ReadError, Reader};
use crate::types::*;
use crate::utils::push;

/// The bytes of a `VisualSampleEntry` before its boxes. See ISO/IEC 14496-12
/// Section 12.1.3.
const VISUAL_SAMPLE_ENTRY_SIZE: usize = 78;

pub(crate) struct Track {
    pub id: u32,
    pub handler_type: [u8; 4],
    pub references: References,
    pub media_timescale: u32,
    pub media_duration: u64,
    pub repetition_count: i32,
    pub width: u32,
    pub height: u32,
    pub sample_table: Option<SampleTable>,
    pub meta: TrackMeta,
}

#[derive(Default)]
pub(crate) struct SampleTable {
    chunk_offsets: Vec<u64>,
    descriptions: Vec<SampleDescription>,
    samples_to_chunks: Vec<SamplesToChunks>,
    sample_sizes: Vec<u32>,
    /// The size of every sample, or zero if `sample_sizes` has the sizes
    common_sample_size: u32,
    times_to_samples: Vec<TimeToSamples>,
    /// The numbers of the samples that do not need other ones. The first sample has the
    /// number 1.
    sync_samples: Vec<u32>,
}

struct SampleDescription {
    format: [u8; 4],
    properties: Properties,
}

/// The number of samples for each chunk from `first_chunk` to the next entry.
#[derive(Default)]
struct SamplesToChunks {
    /// The number of a chunk. The first chunk has the number 1.
    first_chunk: u32,
    samples_per_chunk: u32,
}

#[derive(Default)]
struct TimeToSamples {
    sample_count: u32,
    sample_delta: u32,
}

impl SampleTable {
    pub fn has_chunks(&self) -> bool {
        !self.chunk_offsets.is_empty()
    }

    /// The first known codec of the sample descriptions, and its properties.
    pub fn codec(&self) -> Option<(avifCodecType, &Properties)> {
        self.descriptions
            .iter()
            .map(|description| (codec_type(&description.format), &description.properties))
            .find(|(codec_type, _)| *codec_type != AVIF_CODEC_TYPE_UNKNOWN)
    }

    /// The duration of an image in units of the time scale.
    pub fn image_delta(&self, image_index: u32) -> u32 {
        let mut end = 0_u32;
        self.times_to_samples
            .iter()
            .find(|entry| {
                end = end.wrapping_add(entry.sample_count);
                image_index < end
            })
            .or(self.times_to_samples.last())
            .map_or(1, |entry| entry.sample_delta)
    }

    /// The offset of each chunk and the number of its samples.
    fn chunks(&self) -> impl Iterator<Item = (u64, u32)> + '_ {
        (1..).zip(&self.chunk_offsets).map(|(number, &offset)| {
            let entry = self
                .samples_to_chunks
                .iter()
                .rfind(|entry| entry.first_chunk <= number);
            (offset, entry.map_or(0, |entry| entry.samples_per_chunk))
        })
    }

    pub fn sample_count(&self, diag: &mut Diagnostics) -> Result<u32, avifResult> {
        let mut sum = 0_u32;
        for (_, sample_count) in self.chunks() {
            check_sample_count(sample_count, diag)?;
            sum = sum.checked_add(sample_count).ok_or_else(|| {
                diag.report("Total number of samples exceeds UINT32_MAX");
                AVIF_RESULT_BMFF_PARSE_FAILED
            })?;
        }
        Ok(sum)
    }

    /// Calls `push` with the offset and the size of each sample, also of the one that
    /// ends the function with an error. A limit or a hint of zero is none.
    pub fn for_each_sample(
        &self,
        count_limit: u32,
        size_hint: u64,
        diag: &mut Diagnostics,
        mut push: impl FnMut(u64, u32) -> Result<(), avifResult>,
    ) -> Result<(), avifResult> {
        if count_limit != 0 {
            let mut count_left = count_limit;
            for (_, sample_count) in self.chunks() {
                check_sample_count(sample_count, diag)?;
                count_left = count_left.checked_sub(sample_count).ok_or_else(|| {
                    diag.report("Exceeded avifDecoder's imageCountLimit");
                    AVIF_RESULT_BMFF_PARSE_FAILED
                })?;
            }
        }
        let mut sample_sizes = self.sample_sizes.iter();
        for (mut offset, sample_count) in self.chunks() {
            check_sample_count(sample_count, diag)?;
            for _ in 0..sample_count {
                let size = match self.common_sample_size {
                    0 => *sample_sizes.next().ok_or_else(|| {
                        diag.report("Truncated sample table");
                        AVIF_RESULT_BMFF_PARSE_FAILED
                    })?,
                    size => size,
                };
                push(offset, size)?;
                let end = offset.checked_add(size.into()).ok_or_else(|| {
                    diag.report(format_args!(
                        "Sample table contains an offset/size pair which overflows: [{offset} / {size}]"
                    ));
                    AVIF_RESULT_BMFF_PARSE_FAILED
                })?;
                if size_hint != 0 && end > size_hint {
                    diag.report("Exceeded avifIO's sizeHint, possibly truncated data");
                    return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
                }
                offset = end;
            }
        }
        Ok(())
    }

    /// The indices of the samples that do not need other ones. There may be larger ones
    /// than that of the last sample.
    pub fn sync_samples(&self) -> impl Iterator<Item = usize> + '_ {
        let marked = self.sync_samples.iter();
        // The first sample does not need others, even without a mark.
        core::iter::once(0).chain(marked.filter_map(|number| (*number as usize).checked_sub(1)))
    }

    fn parse(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_children("stbl", offset, content, diag, |child, diag| {
            let content = child.content;
            match child.box_type {
                b"stco" => {
                    self.parse_chunk_offsets("stco", content, diag, |s| s.read_u32().map(u64::from))
                }
                b"co64" => self.parse_chunk_offsets("co64", content, diag, Reader::read_u64),
                b"stsc" => self.parse_samples_to_chunks(content, diag),
                b"stsz" => self.parse_sample_sizes(content, diag),
                b"stss" => self.parse_sync_samples(content, diag),
                b"stts" => self.parse_times_to_samples(content, diag),
                b"stsd" => self.parse_descriptions(child.offset, content, diag),
                _ => Ok(()),
            }
        })
    }

    fn parse_chunk_offsets<'a>(
        &mut self,
        name: &str,
        content: &'a [u8],
        diag: &mut Diagnostics,
        read_offset: impl Fn(&mut Reader<'a>) -> Result<u64, ReadError>,
    ) -> Result<(), avifResult> {
        parse_box(name, content, diag, |s, _| {
            s.read_flags_of_version(0)?;
            for _ in 0..s.read_u32()? {
                push(&mut self.chunk_offsets, read_offset(s)?)?;
            }
            Ok(())
        })
    }

    fn parse_samples_to_chunks(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("stsc", content, diag, |s, diag| {
            s.read_flags_of_version(0)?;
            let mut previous = None;
            for _ in 0..s.read_u32()? {
                let entry = push(&mut self.samples_to_chunks, SamplesToChunks::default())?;
                entry.first_chunk = s.read_u32()?;
                entry.samples_per_chunk = s.read_u32()?;
                // The index of the sample description
                s.read_u32()?;

                let first_chunk = entry.first_chunk;
                match previous {
                    None if first_chunk != 1 => {
                        diag.report(format_args!(
                            "Box[stsc] does not begin with chunk 1 [{first_chunk}]"
                        ));
                        return Err(AVIF_RESULT_BMFF_PARSE_FAILED.into());
                    }
                    Some(previous) if first_chunk <= previous => {
                        diag.report("Box[stsc] chunks are not strictly increasing");
                        return Err(AVIF_RESULT_BMFF_PARSE_FAILED.into());
                    }
                    _ => previous = Some(first_chunk),
                }
            }
            Ok(())
        })
    }

    fn parse_sample_sizes(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("stsz", content, diag, |s, _| {
            s.read_flags_of_version(0)?;
            let common_size = s.read_u32()?;
            let sample_count = s.read_u32()?;
            if common_size > 0 {
                self.common_sample_size = common_size;
                return Ok(());
            }
            for _ in 0..sample_count {
                let size = push(&mut self.sample_sizes, 0)?;
                *size = s.read_u32()?;
            }
            Ok(())
        })
    }

    fn parse_sync_samples(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("stss", content, diag, |s, _| {
            s.read_flags_of_version(0)?;
            for _ in 0..s.read_u32()? {
                push(&mut self.sync_samples, s.read_u32()?)?;
            }
            Ok(())
        })
    }

    fn parse_times_to_samples(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("stts", content, diag, |s, _| {
            s.read_flags_of_version(0)?;
            for _ in 0..s.read_u32()? {
                let entry = push(&mut self.times_to_samples, TimeToSamples::default())?;
                entry.sample_count = s.read_u32()?;
                entry.sample_delta = s.read_u32()?;
            }
            Ok(())
        })
    }

    fn parse_descriptions(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_box("stsd", content, diag, |s, diag| {
            let (version, _) = s.read_version_and_flags()?;
            if version > 1 {
                diag.report(format_args!(
                    "Box[stsd]: Expecting box version 0 or 1, got version {version}"
                ));
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED.into());
            }
            for _ in 0..s.read_u32()? {
                let header = s.read_box_header()?;
                let offset = offset.wrapping_add(s.offset as u64);
                let entry = s.read(header.size)?;
                let description = SampleDescription {
                    format: header.type_0,
                    properties: Properties::default(),
                };
                let description = push(&mut self.descriptions, description)?;
                if codec_type(&description.format) == AVIF_CODEC_TYPE_UNKNOWN {
                    continue;
                }
                let Some(boxes) = entry.get(VISUAL_SAMPLE_ENTRY_SIZE..) else {
                    diag.report("Not enough bytes to parse VisualSampleEntry");
                    return Err(AVIF_RESULT_BMFF_PARSE_FAILED.into());
                };
                let offset = offset.wrapping_add(VISUAL_SAMPLE_ENTRY_SIZE as u64);
                description.properties.parse(offset, boxes, true, diag)?;
            }
            Ok(())
        })
    }
}

fn check_sample_count(sample_count: u32, diag: &mut Diagnostics) -> Result<(), avifResult> {
    if sample_count == 0 {
        diag.report("Sample table contains a chunk with 0 samples");
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    Ok(())
}

/// A box in another box.
struct ChildBox<'a> {
    box_type: &'a [u8; 4],
    /// The position of the content in the file
    offset: u64,
    content: &'a [u8],
}

/// Calls `parse` for each box in the content of a box. `offset` is the position of the
/// content in the file.
fn parse_children(
    name: &str,
    offset: u64,
    content: &[u8],
    diag: &mut Diagnostics,
    mut parse: impl FnMut(ChildBox, &mut Diagnostics) -> Result<(), avifResult>,
) -> Result<(), avifResult> {
    parse_box(name, content, diag, |s, diag| {
        while !s.remaining().is_empty() {
            let header = s.read_box_header()?;
            let child = ChildBox {
                box_type: &header.type_0,
                offset: offset.wrapping_add(s.offset as u64),
                content: s.read(header.size)?,
            };
            parse(child, diag)?;
        }
        Ok(())
    })
}

impl Track {
    fn new() -> Result<Self, avifResult> {
        Ok(Self {
            id: 0,
            handler_type: [0; 4],
            references: References::default(),
            media_timescale: 0,
            media_duration: 0,
            repetition_count: 0,
            width: 0,
            height: 0,
            sample_table: None,
            meta: TrackMeta::new()?,
        })
    }

    /// The sample table, if it has chunks and the track has an ID.
    pub fn usable_sample_table(&self) -> Option<&SampleTable> {
        self.sample_table
            .as_ref()
            .filter(|table| self.id != 0 && table.has_chunks())
    }

    fn parse(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        let mut duration = None;
        let mut edit = None;
        parse_children("trak", offset, content, diag, |child, diag| {
            match child.box_type {
                b"tkhd" => {
                    if duration.is_some() {
                        diag.report("Box[trak] contains a duplicate unique box of type 'tkhd'");
                        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
                    }
                    let header = boxes::track_header(child.content, diag)?;
                    self.id = header.id;
                    self.width = header.width;
                    self.height = header.height;
                    duration = Some(header.duration);
                }
                b"meta" => self.meta.parse(child.offset, child.content, diag)?,
                b"mdia" => self.parse_media(child.offset, child.content, diag)?,
                b"tref" => self.parse_references(child.content, diag)?,
                b"edts" => {
                    if edit.is_some() {
                        diag.report("Box[trak] contains a duplicate unique box of type 'edts'");
                        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
                    }
                    edit = Some(boxes::edit(child.content, diag)?);
                }
                _ => {}
            }
            Ok(())
        })?;
        let Some(duration) = duration else {
            diag.report("Box[trak] does not contain a mandatory [tkhd] box");
            return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
        };
        self.repetition_count = match edit {
            None => AVIF_REPETITION_COUNT_UNKNOWN,
            Some(None) => 0,
            Some(Some(segment_duration)) => repetition_count(duration, segment_duration, diag)?,
        };
        Ok(())
    }

    fn parse_media(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_children("mdia", offset, content, diag, |child, diag| {
            match child.box_type {
                b"mdhd" => {
                    let header = boxes::media_header(child.content, diag)?;
                    self.media_timescale = header.timescale;
                    self.media_duration = header.duration;
                }
                b"minf" => self.parse_media_information(child.offset, child.content, diag)?,
                b"hdlr" => self.handler_type = boxes::handler(child.content, diag)?,
                _ => {}
            }
            Ok(())
        })
    }

    fn parse_media_information(
        &mut self,
        offset: u64,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_children("minf", offset, content, diag, |child, diag| {
            if child.box_type != b"stbl" {
                return Ok(());
            }
            if self.sample_table.is_some() {
                diag.report("Duplicate Box[stbl] for a single track detected");
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
            }
            let table = self.sample_table.insert(SampleTable::default());
            table.parse(child.offset, child.content, diag)
        })
    }

    fn parse_references(
        &mut self,
        content: &[u8],
        diag: &mut Diagnostics,
    ) -> Result<(), avifResult> {
        parse_children("tref", 0, content, diag, |child, _| {
            if !matches!(child.box_type, b"auxl" | b"prem") {
                return Ok(());
            }
            let (ids, _) = child.content.as_chunks();
            if ids.is_empty() {
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
            }
            for id in ids {
                let to_id = u32::from_be_bytes(*id);
                // Zero is not the ID of a track.
                if to_id != 0 {
                    self.references.push(*child.box_type, to_id)?;
                }
            }
            Ok(())
        })
    }

    /// Whether the track has images, so that it needs dimensions.
    fn is_visual(&self) -> bool {
        matches!(&self.handler_type, b"pict" | b"vide" | b"auxv")
    }
}

/// How often a segment repeats after its first time.
fn repetition_count(
    track_duration: u64,
    segment_duration: u64,
    diag: &mut Diagnostics,
) -> Result<i32, avifResult> {
    if track_duration == AVIF_INDEFINITE_DURATION64 {
        return Ok(AVIF_REPETITION_COUNT_INFINITE);
    }
    if track_duration == 0 {
        diag.report("Invalid track duration 0.");
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    // `edit` checked that the segment is not empty.
    let count = track_duration.div_ceil(segment_duration) - 1;
    Ok(i32::try_from(count).unwrap_or(AVIF_REPETITION_COUNT_INFINITE))
}

/// Appends the tracks in a `moov` box. `offset` is the position of the content in the
/// file. A limit of zero is no limit.
pub(crate) fn parse_movie(
    tracks: &mut Vec<Track>,
    offset: u64,
    content: &[u8],
    size_limit: u32,
    dimension_limit: u32,
    diag: &mut Diagnostics,
) -> Result<(), avifResult> {
    let mut has_track = false;
    parse_children("moov", offset, content, diag, |child, diag| {
        if child.box_type != b"trak" {
            return Ok(());
        }
        let track = push(tracks, Track::new()?)?;
        track.parse(child.offset, child.content, diag)?;
        has_track = true;
        let &mut Track {
            id, width, height, ..
        } = track;
        if track.is_visual() {
            if width == 0 || height == 0 {
                diag.report(format_args!(
                    "Track ID [{id}] has an invalid size [{width}x{height}]"
                ));
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
            }
            if dimensions_too_large(width, height, size_limit, dimension_limit) {
                diag.report(format_args!(
                    "Track ID [{id}] dimensions are too large [{width}x{height}]"
                ));
                return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
            }
        }
        Ok(())
    })?;
    if !has_track {
        diag.report("moov box does not contain any tracks");
        return Err(AVIF_RESULT_BMFF_PARSE_FAILED);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::tests::push_box;

    const PARSE_FAILED: avifResult = AVIF_RESULT_BMFF_PARSE_FAILED;

    /// The content of a full box of version 0.
    fn words(values: &[u32]) -> Vec<u8> {
        let words = [0].iter().chain(values);
        words.flat_map(|value| value.to_be_bytes()).collect()
    }

    fn boxes(list: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (box_type, content) in list {
            push_box(&mut bytes, box_type, content);
        }
        bytes
    }

    fn sample_table(list: &[(&[u8; 4], &[u8])]) -> Result<SampleTable, avifResult> {
        let mut table = SampleTable::default();
        table.parse(0, &boxes(list), &mut Diagnostics::ignored())?;
        Ok(table)
    }

    /// The offsets and the sizes of the samples.
    fn samples(
        table: &SampleTable,
        count_limit: u32,
        size_hint: u64,
    ) -> Result<Vec<(u64, u32)>, avifResult> {
        let mut samples = Vec::new();
        let mut diag = Diagnostics::ignored();
        table.for_each_sample(count_limit, size_hint, &mut diag, |offset, size| {
            samples.push((offset, size));
            Ok(())
        })?;
        Ok(samples)
    }

    #[test]
    fn samples_follow_each_other_in_their_chunk() {
        let table = sample_table(&[
            (b"stco", &words(&[2, 100, 200])),
            (b"co64", &words(&[1, 1, 0])),
            // Two samples in the first two chunks, one from then on
            (b"stsc", &words(&[2, 1, 2, 1, 3, 1, 1])),
            (b"stsz", &words(&[0, 5, 1, 2, 3, 4, 5])),
            (b"stss", &words(&[3, 3, 0, 9])),
        ]);
        let table = table.ok().unwrap();
        let expected = [(100, 1), (101, 2), (200, 3), (203, 4), (1 << 32, 5)];
        let end = (1 << 32) + 5;
        for (count_limit, size_hint) in [(0, 0), (5, end)] {
            assert_eq!(samples(&table, count_limit, size_hint), Ok(expected.into()));
        }
        assert_eq!(samples(&table, 4, 0), Err(PARSE_FAILED));
        assert_eq!(samples(&table, 0, end - 1), Err(PARSE_FAILED));
        assert_eq!(table.sample_count(&mut Diagnostics::ignored()), Ok(5));
        assert!(table.sync_samples().eq([0, 2, 8]));
    }

    #[test]
    fn a_sample_table_must_be_complete() {
        let chunks = words(&[1, 100]);
        let two_samples = words(&[1, 1, 2, 1]);
        for (list, expected) in [
            (&[(b"stco", &chunks[..])][..], Err(PARSE_FAILED)),
            (
                &[(b"stco", &chunks), (b"stsc", &words(&[1, 1, 0, 1]))],
                Err(PARSE_FAILED),
            ),
            (
                &[
                    (b"stco", &chunks),
                    (b"stsc", &two_samples),
                    (b"stsz", &words(&[0, 1, 7])),
                ],
                Err(PARSE_FAILED),
            ),
            (
                &[
                    (b"stco", &chunks),
                    (b"stsc", &two_samples),
                    (b"stsz", &words(&[7, 0])),
                ],
                Ok(vec![(100, 7), (107, 7)]),
            ),
            (
                &[
                    (b"co64", &words(&[1, u32::MAX, u32::MAX - 7])),
                    (b"stsc", &two_samples),
                    (b"stsz", &words(&[4, 0])),
                ],
                Err(PARSE_FAILED),
            ),
        ] {
            let table = sample_table(list).ok().unwrap();
            assert_eq!(samples(&table, 0, 0), expected);
        }
    }

    #[test]
    fn an_error_keeps_the_same_samples_as_in_c() {
        let mut table = SampleTable::default();
        let content = boxes(&[
            (b"stco", &words(&[1, 100])),
            (b"stsc", &words(&[1, 1, 2, 1])),
            (b"stsz", &words(&[0, 2, 7])),
        ]);
        let result = table.parse(0, &content, &mut Diagnostics::ignored());
        assert_eq!(result, Err(PARSE_FAILED));
        assert_eq!(table.sample_sizes, [7, 0]);

        let mut samples = Vec::new();
        let result = table.for_each_sample(0, 106, &mut Diagnostics::ignored(), |offset, size| {
            samples.push((offset, size));
            Ok(())
        });
        assert_eq!(result, Err(PARSE_FAILED));
        assert_eq!(samples, [(100, 7)]);
    }

    #[test]
    fn the_number_of_samples_has_32_bits() {
        let count = |samples_per_chunk| {
            let table = sample_table(&[
                (b"stco", &words(&[2, 0, 0])),
                (b"stsc", &words(&[2, 1, 1, 1, 2, samples_per_chunk, 1])),
            ]);
            table
                .ok()
                .unwrap()
                .sample_count(&mut Diagnostics::ignored())
        };
        assert_eq!(count(u32::MAX - 1), Ok(u32::MAX));
        assert_eq!(count(u32::MAX), Err(PARSE_FAILED));
    }

    #[test]
    fn chunk_numbers_start_at_one_and_increase() {
        for (values, is_valid) in [
            (&[0][..], true),
            (&[1, 1, 1, 1], true),
            (&[1, 0, 1, 1], false),
            (&[1, 2, 1, 1], false),
            (&[2, 1, 1, 1, 2, 1, 1], true),
            (&[2, 1, 1, 1, 1, 1, 1], false),
            (&[2, 1, 1, 1], false),
        ] {
            let table = sample_table(&[(b"stsc", &words(values))]);
            assert_eq!(table.is_ok(), is_valid, "{values:?}");
        }
    }

    #[test]
    fn the_last_duration_stands_for_all_other_images() {
        let deltas = |values: &[u32]| {
            let table = sample_table(&[(b"stts", &words(values))]).ok().unwrap();
            [0, 1, 2, 3, 9].map(|index| table.image_delta(index))
        };
        assert_eq!(deltas(&[0]), [1; 5]);
        assert_eq!(deltas(&[2, 2, 10, 1, 20]), [10, 10, 20, 20, 20]);
        // The sum of the counts wraps around, like in C.
        assert_eq!(deltas(&[3, u32::MAX, 5, 3, 6, 1, 7]), [5; 5]);
    }

    #[test]
    fn a_sample_description_has_the_properties_of_a_known_codec() {
        let mut entry = vec![0; VISUAL_SAMPLE_ENTRY_SIZE];
        let short = boxes(&[(b"av01", &entry[1..])]);
        push_box(&mut entry, b"pasp", &[0; 8]);
        let entries = boxes(&[(b"mp4v", b""), (b"av01", &entry)]);
        let description = |version: u8, count: u32, entries: &[u8]| {
            let content = [&[version, 0, 0, 0][..], &count.to_be_bytes(), entries].concat();
            sample_table(&[(b"stsd", &content)])
        };

        for version in [0, 1] {
            let table = description(version, 2, &entries).ok().unwrap();
            let (codec, properties) = table.codec().unwrap();
            assert_eq!(codec, AVIF_CODEC_TYPE_AV1);
            assert!(properties.pixel_aspect_ratio().is_some());
        }
        assert!(description(0, 1, &entries).is_ok_and(|table| table.codec().is_none()));
        for (version, count, entries) in [(2, 2, &entries), (0, 3, &entries), (0, 1, &short)] {
            let table = description(version, count, entries);
            assert_eq!(table.err(), Some(PARSE_FAILED));
        }
    }

    /// The content of a `tkhd` box with the ID 7.
    fn track_header(duration: u32, width: u32, height: u32) -> Vec<u8> {
        let mut content = vec![0; 84];
        content[15] = 7;
        content[20..24].copy_from_slice(&duration.to_be_bytes());
        content[76..80].copy_from_slice(&(width << 16).to_be_bytes());
        content[80..84].copy_from_slice(&(height << 16).to_be_bytes());
        content
    }

    fn movie(track: &[(&[u8; 4], &[u8])]) -> Result<Track, avifResult> {
        let content = boxes(&[(b"free", b""), (b"trak", &boxes(track))]);
        let mut tracks = Vec::new();
        parse_movie(
            &mut tracks,
            0,
            &content,
            100,
            50,
            &mut Diagnostics::ignored(),
        )?;
        assert_eq!(tracks.len(), 1);
        Ok(tracks.remove(0))
    }

    #[test]
    fn a_track_repeats_until_its_end() {
        let edit = |flags: u8, segment_duration: u32| {
            let segment = segment_duration.to_be_bytes();
            let list = [&[0, 0, 0, flags, 0, 0, 0, 1][..], &segment].concat();
            boxes(&[(b"elst", &list)])
        };
        let count = |duration, edit: Option<Vec<u8>>| {
            let header = track_header(duration, 0, 0);
            let mut list: Vec<(&[u8; 4], &[u8])> = vec![(b"tkhd", &header)];
            if let Some(edit) = &edit {
                list.push((b"edts", edit));
            }
            movie(&list).map(|track| track.repetition_count)
        };
        assert_eq!(count(10, None), Ok(AVIF_REPETITION_COUNT_UNKNOWN));
        assert_eq!(count(10, Some(edit(0, 5))), Ok(0));
        assert_eq!(count(10, Some(edit(1, 5))), Ok(1));
        assert_eq!(count(11, Some(edit(1, 5))), Ok(2));
        assert_eq!(count(1, Some(edit(1, 5))), Ok(0));
        assert_eq!(count(0, Some(edit(1, 5))), Err(PARSE_FAILED));
        assert_eq!(count(0x8000_0000, Some(edit(1, 1))), Ok(i32::MAX));
        for duration in [0x8000_0001, u32::MAX] {
            let count = count(duration, Some(edit(1, 1)));
            assert_eq!(count, Ok(AVIF_REPETITION_COUNT_INFINITE));
        }
    }

    #[test]
    fn a_track_has_one_header() {
        let header = track_header(1, 0, 0);
        assert!(movie(&[(b"tkhd", &header)]).is_ok_and(|track| track.id == 7));
        assert_eq!(movie(&[]).err(), Some(PARSE_FAILED));
        let twice = movie(&[(b"tkhd", &header), (b"tkhd", &header)]);
        assert_eq!(twice.err(), Some(PARSE_FAILED));
    }

    #[test]
    fn a_track_with_images_has_dimensions_within_the_limits() {
        for (handler, width, height, is_valid) in [
            (b"soun", 0, 0, true),
            (b"pict", 0, 1, false),
            (b"vide", 2, 50, true),
            (b"vide", 11, 10, false),
            (b"auxv", 1, 51, false),
        ] {
            let mut handler_box = vec![0; 25];
            handler_box[8..12].copy_from_slice(handler);
            let track = movie(&[
                (b"tkhd", &track_header(1, width, height)),
                (b"mdia", &boxes(&[(b"hdlr", &handler_box)])),
            ]);
            assert_eq!(track.is_ok(), is_valid, "{width}x{height}");
        }
    }

    #[test]
    fn references_have_an_id_at_least() {
        let track = |references: &[(&[u8; 4], &[u8])]| {
            movie(&[
                (b"tkhd", &track_header(1, 0, 0)),
                (b"tref", &boxes(references)),
            ])
        };
        let references = track(&[
            (b"auxl", &[0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 3, 9]),
            (b"cdsc", &[0, 0, 0, 4]),
        ])
        .map(|track| track.references);
        assert!(references.is_ok_and(|references| {
            references.to(b"auxl").eq([2, 3]) && !references.contains_kind(b"cdsc")
        }));
        assert_eq!(track(&[(b"prem", &[0; 3])]).err(), Some(PARSE_FAILED));
    }

    #[test]
    fn a_track_has_one_sample_table() {
        let table = boxes(&[(b"stco", &words(&[1, 1]))]);
        let once = boxes(&[(b"minf", &boxes(&[(b"stbl", &table)]))]);
        let twice = [&once[..], &once].concat();
        let track = |media: &[u8]| movie(&[(b"tkhd", &track_header(1, 0, 0)), (b"mdia", media)]);
        assert!(track(&once).is_ok_and(|track| track.usable_sample_table().is_some()));
        assert_eq!(track(&twice).err(), Some(PARSE_FAILED));
        assert!(track(&[]).is_ok_and(|track| track.usable_sample_table().is_none()));
    }
}
