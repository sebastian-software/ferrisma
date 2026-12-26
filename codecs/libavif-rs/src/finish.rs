// Copyright 2019 Joe Drago. All rights reserved.
// SPDX-License-Identifier: BSD-2-Clause

// Ported from upstream/libavif/src/write.c.

//! Makes the file from the items of an encoder. The names of the fields are in ISO/IEC
//! 14496-12 and ISO/IEC 23008-12.

#![forbid(unsafe_code)]
#![warn(nonstandard_style, unused, clippy::all)]

use std::time::{SystemTime, UNIX_EPOCH};

use crate::codec::{can_encode, EncodedSample};
use crate::encoder::{encode_error, Content, EncoderData, Item};
use crate::input::SharedDiagnostics;
use crate::item_properties::{
    auxiliary_type, codec_configuration, write_track_properties, ItemProperties,
};
use crate::rawdata::GrowableBuffer;
use crate::source::ImageView;
use crate::stream::Writer;
use crate::tiles::is_alpha;
use crate::types::*;
use crate::utils::{push, vec_with_capacity};

type FileWriter<'a> = Writer<GrowableBuffer<'a>>;

/// What the file needs of the settings in an [`avifEncoder`].
pub(crate) struct FileSettings {
    codec_choice: avifCodecChoice,
    extra_layer_count: u32,
    recipe: avifSampleTransformRecipe,
    timescale: u64,
    repetition_count: i32,
    creation_time: u64,
    modification_time: u64,
}

/// The seconds between the epoch of the files, 1904, and that of Unix.
const SECONDS_TO_UNIX_EPOCH: u64 = 2_082_844_800;

/// The identity in the matrix of a movie or of a track
#[rustfmt::skip]
const UNITY_MATRIX: [u32; 9] = [
    0x0001_0000, 0, 0,
    0, 0x0001_0000, 0,
    0, 0, 0x4000_0000,
];

impl FileSettings {
    pub fn new(encoder: &avifEncoder) -> Self {
        Self {
            codec_choice: encoder.codecChoice,
            extra_layer_count: encoder.extraLayerCount,
            recipe: encoder.sampleTransformRecipe,
            timescale: encoder.timescale,
            repetition_count: encoder.repetitionCount,
            creation_time: encoder.creationTime,
            modification_time: encoder.modificationTime,
        }
    }

    fn times(&self) -> Times {
        let modification = match self.modification_time {
            0 => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH);
                now.map_or(0, |now| now.as_secs())
            }
            time => time,
        };
        let creation = match self.creation_time {
            0 => modification,
            time => time,
        };
        Times {
            creation: creation.wrapping_add(SECONDS_TO_UNIX_EPOCH),
            modification: modification.wrapping_add(SECONDS_TO_UNIX_EPOCH),
        }
    }
}

/// The times of the last changes, in seconds.
#[derive(Clone, Copy)]
struct Times {
    creation: u64,
    modification: u64,
}

/// How wide the IDs and the number of the items are in some boxes.
#[derive(Clone, Copy)]
struct IdFormat {
    is_large: bool,
}

impl IdFormat {
    fn new(highest_id: u32, item_count: usize) -> Self {
        Self {
            is_large: highest_id > 0xffff || item_count > 0xffff,
        }
    }

    /// The version of a box, which depends on the width.
    fn version(self, small: u8, large: u8) -> u8 {
        if self.is_large {
            large
        } else {
            small
        }
    }

    /// Writes an ID or a number of items.
    fn write(self, w: &mut FileWriter, value: u32) -> Result<(), avifResult> {
        if self.is_large {
            w.write_u32(value)
        } else {
            w.write_u16(value as u16)
        }
    }
}

/// For each item, the places in the file for the offset of its data. A layered image has one
/// for each layer.
struct OffsetPlaces(Vec<Vec<usize>>);

impl OffsetPlaces {
    fn new(item_count: usize) -> Result<Self, avifResult> {
        let mut places = vec_with_capacity(item_count)?;
        places.resize_with(item_count, Vec::new);
        Ok(Self(places))
    }

    fn of(&mut self, item: &Item) -> &mut Vec<usize> {
        &mut self.0[item.id as usize - 1]
    }

    /// Writes an offset that is not known yet.
    fn write(&mut self, w: &mut FileWriter, item: &Item) -> Result<(), avifResult> {
        push(self.of(item), w.offset)?;
        w.write_u32(0)
    }
}

/// Ends the encoding and writes the file.
pub(crate) fn finish(
    data: &mut EncoderData,
    settings: &FileSettings,
    diag: &mut SharedDiagnostics,
    statistics: &mut avifIOStats,
    w: &mut FileWriter,
) -> Result<(), avifResult> {
    if data.items.is_empty() {
        return Err(AVIF_RESULT_NO_CONTENT);
    }
    if !can_encode(settings.codec_choice) {
        return Err(AVIF_RESULT_NO_CODEC_AVAILABLE);
    }
    finish_codecs(data, diag)?;
    for item in &data.items {
        item.configuration()?;
    }

    let times = settings.times();
    // Sequences of layered images are not supported.
    let is_sequence = settings.extra_layer_count == 0 && data.durations.len() > 1;
    let mut places = OffsetPlaces::new(data.items.len())?;
    write_file_type(w, data, is_sequence)?;
    write_meta(w, data, settings.recipe, &mut places)?;
    if is_sequence {
        write_movie(w, data, settings, times, &mut places)?;
    }
    let mut media_data = MediaData::default();
    let is_layered = settings.extra_layer_count > 0;
    let result = w.write_box(b"mdat", |w| {
        media_data.start = w.offset;
        media_data.write(w, &data.items, is_layered, &mut places)
    });
    statistics.colorOBUSize = media_data.color_size;
    statistics.alphaOBUSize = media_data.alpha_size;
    data.gain_map_size = media_data.gain_map_size;
    result?;
    w.finish();
    Ok(())
}

/// Gets the last samples from the codecs. There must be one for each image or layer.
fn finish_codecs(data: &mut EncoderData, diag: &mut SharedDiagnostics) -> Result<(), avifResult> {
    for item in &mut data.items {
        let Content::Image(image) = &mut item.content else {
            continue;
        };
        if !image.codec.finish(diag, &mut image.output) {
            return Err(encode_error(item.category));
        }
        let sample_count = image.output.samples().len();
        if sample_count != data.durations.len() {
            return Err(encode_error(item.category));
        }
        let layer_count = image.extra_layer_count as usize + 1;
        if layer_count > 1 && sample_count != layer_count {
            diag.report(format_args!(
                "Expected {layer_count} frames given to avifEncoderAddImage() to encode this \
                 layered image according to extraLayerCount, but got {sample_count} frames."
            ));
            return Err(AVIF_RESULT_INVALID_ARGUMENT);
        }
    }
    Ok(())
}

fn write_file_type(
    w: &mut FileWriter,
    data: &EncoderData,
    is_sequence: bool,
) -> Result<(), avifResult> {
    let image = data.metadata.view();
    // The brand for files with a sequence that has only sync samples. Images without layers
    // could have it too, but it is optional.
    let has_intra_sequence = is_sequence
        && data.items.iter().any(|item| {
            let mut samples = item.samples();
            samples.len() != 0 && samples.all(|sample| sample.is_sync)
        });
    let has_tone_mapped_image = data.items.iter().any(|item| &item.item_type == b"tmap");
    let profile = match (image.depth, image.yuvFormat) {
        (8 | 10, AVIF_PIXEL_FORMAT_YUV420) => Some(b"MA1B"),
        (8 | 10, AVIF_PIXEL_FORMAT_YUV444) => Some(b"MA1A"),
        _ => None,
    };
    w.write_box(b"ftyp", |w| {
        w.write(if is_sequence { b"avis" } else { b"avif" })?;
        w.write_u32(0)?; // minor_version
        w.write(b"avif")?;
        if has_intra_sequence {
            w.write(b"avio")?;
        }
        if is_sequence {
            w.write(b"avismsf1iso8")?;
        }
        w.write(b"mif1miaf")?;
        if let Some(profile) = profile {
            w.write(profile)?;
        }
        if has_tone_mapped_image {
            w.write(b"tmap")?;
        }
        Ok(())
    })
}

fn write_meta(
    w: &mut FileWriter,
    data: &mut EncoderData,
    recipe: avifSampleTransformRecipe,
    places: &mut OffsetPlaces,
) -> Result<(), avifResult> {
    let ids = IdFormat::new(data.last_id, data.items.len());
    w.write_full_box(b"meta", (0, 0), |w| {
        let mut items = vec_with_capacity(data.items.len())?;
        items.extend(&data.items);
        write_handler(w, b"pict")?;
        if let Some(primary_item) = data.primary_item {
            w.write_full_box(b"pitm", (ids.version(0, 1), 0), |w| {
                ids.write(w, primary_item)
            })?;
        }
        write_item_locations(w, &items, ids, places)?;
        write_item_infos(w, &items, ids)?;
        write_item_references(w, &items, ids)?;
        write_item_properties(w, data, recipe, ids)?;
        if !data.alternatives.is_empty() {
            // The ID of the group must be different from those of the items.
            let group_id = data
                .last_id
                .checked_add(1)
                .ok_or(AVIF_RESULT_INTERNAL_ERROR)?;
            data.last_id = group_id;
            write_alternatives(w, group_id, &data.alternatives)?;
        }
        Ok(())
    })
}

fn write_handler(w: &mut FileWriter, handler_type: &[u8; 4]) -> Result<(), avifResult> {
    w.write_full_box(b"hdlr", (0, 0), |w| {
        w.write_u32(0)?; // pre_defined
        w.write(handler_type)?;
        w.write_zeros(12)?; // reserved
        w.write_u8(0) // name
    })
}

fn write_item_locations(
    w: &mut FileWriter,
    items: &[&Item],
    ids: IdFormat,
    places: &mut OffsetPlaces,
) -> Result<(), avifResult> {
    w.write_full_box(b"iloc", (ids.version(0, 2), 0), |w| {
        // Offsets and lengths have four bytes. There are no base offsets and indices.
        w.write(&[0x44, 0])?;
        ids.write(w, items.len() as u32)?;
        for item in items {
            ids.write(w, item.id)?;
            if ids.is_large {
                w.write_u16(0)?; // construction_method
            }
            w.write_u16(0)?; // data_reference_index
            let layer_count = item
                .coded_image()
                .map_or(1, |image| image.extra_layer_count + 1);
            w.write_u16(layer_count as u16)?; // extent_count
                                              // In a sequence, the item is the first image.
            let mut samples = item.samples();
            for _ in 0..layer_count {
                let size = match &item.content {
                    Content::Image(_) => samples.next().map_or(0, |sample| sample.data.len()),
                    Content::Payload(payload) => payload.len(),
                };
                places.write(w, item)?;
                w.write_u32(size as u32)?;
            }
        }
        Ok(())
    })
}

fn write_item_infos(w: &mut FileWriter, items: &[&Item], ids: IdFormat) -> Result<(), avifResult> {
    w.write_full_box(b"iinf", (ids.version(0, 1), 0), |w| {
        ids.write(w, items.len() as u32)?;
        for item in items {
            let flags = item.is_hidden.into();
            w.write_full_box(b"infe", (ids.version(2, 3), flags), |w| {
                ids.write(w, item.id)?;
                w.write_u16(0)?; // item_protection_index
                w.write(&item.item_type)?;
                w.write(item.name.to_bytes_with_nul())?;
                if &item.item_type == b"mime" {
                    w.write(AVIF_CONTENT_TYPE_XMP.to_bytes_with_nul())?;
                }
                Ok(())
            })?;
        }
        Ok(())
    })
}

fn write_item_references(
    w: &mut FileWriter,
    items: &[&Item],
    ids: IdFormat,
) -> Result<(), avifResult> {
    let mut inputs = vec_with_capacity(items.len())?;
    inputs.extend(
        items
            .iter()
            .filter_map(|item| Some((item.derived_image?, item.id))),
    );
    inputs.sort_unstable();
    if inputs.is_empty() && items.iter().all(|item| item.reference.is_none()) {
        return Ok(());
    }
    w.write_full_box(b"iref", (ids.version(0, 1), 0), |w| {
        for item in items {
            let start = inputs.partition_point(|(derived, _)| *derived < item.id);
            let end = inputs.partition_point(|(derived, _)| *derived <= item.id);
            let inputs = &inputs[start..end];
            if !inputs.is_empty() {
                w.write_box(b"dimg", |w| {
                    ids.write(w, item.id)?;
                    w.write_u16(inputs.len() as u16)?;
                    inputs.iter().try_for_each(|(_, id)| ids.write(w, *id))
                })?;
            }
            if let Some(reference) = item.reference {
                w.write_box(&reference.kind, |w| {
                    ids.write(w, item.id)?;
                    w.write_u16(1)?;
                    ids.write(w, reference.to_id)
                })?;
            }
        }
        Ok(())
    })
}

fn write_item_properties(
    w: &mut FileWriter,
    data: &EncoderData,
    recipe: avifSampleTransformRecipe,
    ids: IdFormat,
) -> Result<(), avifResult> {
    let properties = ItemProperties::new(data, recipe)?;
    w.write_box(b"iprp", |w| {
        w.write_box(b"ipco", |w| {
            properties.boxes.iter().try_for_each(|bytes| w.write(bytes))
        })?;
        w.write_full_box(b"ipma", (ids.version(0, 1), 0), |w| {
            let items = data.items.iter().zip(&properties.associations);
            let items = items.filter(|(_, associations)| !associations.is_empty());
            w.write_u32(items.clone().count() as u32)?;
            for (item, associations) in items {
                ids.write(w, item.id)?;
                let count = u8::try_from(associations.len());
                w.write_u8(count.map_err(|_| AVIF_RESULT_INTERNAL_ERROR)?)?;
                for association in associations {
                    w.write_u8(u8::from(association.is_essential) << 7 | association.index)?;
                }
            }
            Ok(())
        })
    })
}

fn write_alternatives(w: &mut FileWriter, group_id: u32, items: &[u32]) -> Result<(), avifResult> {
    w.write_box(b"grpl", |w| {
        w.write_full_box(b"altr", (0, 0), |w| {
            w.write_u32(group_id)?;
            w.write_u32(items.len() as u32)?;
            items.iter().try_for_each(|id| w.write_u32(*id))
        })
    })
}

/// How long a sequence is, in timescales.
#[derive(Clone, Copy)]
struct Durations {
    once: u64,
    with_repetitions: u64,
}

impl Durations {
    fn new(durations: &[u64], repetition_count: i32) -> Result<Self, avifResult> {
        let once = durations.iter().copied().fold(0, u64::wrapping_add);
        let with_repetitions = match repetition_count {
            AVIF_REPETITION_COUNT_INFINITE => AVIF_INDEFINITE_DURATION64,
            count => {
                let count = u64::try_from(count).map_err(|_| AVIF_RESULT_INVALID_ARGUMENT)?;
                if once == 0 {
                    return Err(AVIF_RESULT_INTERNAL_ERROR);
                }
                once.checked_mul(count + 1)
                    .ok_or(AVIF_RESULT_INVALID_ARGUMENT)?
            }
        };
        Ok(Self {
            once,
            with_repetitions,
        })
    }
}

fn write_movie(
    w: &mut FileWriter,
    data: &EncoderData,
    settings: &FileSettings,
    times: Times,
    places: &mut OffsetPlaces,
) -> Result<(), avifResult> {
    let durations = Durations::new(&data.durations, settings.repetition_count)?;
    w.write_box(b"moov", |w| {
        w.write_full_box(b"mvhd", (1, 0), |w| {
            write_times(w, times)?;
            w.write_u32(settings.timescale as u32)?;
            w.write_u64(durations.with_repetitions)?;
            w.write_u32(0x0001_0000)?; // rate
            w.write_u16(0x0100)?; // volume
            w.write_zeros(10)?; // reserved
            write_matrix(w)?;
            w.write_zeros(24)?; // pre_defined
            w.write_u32(data.items.len() as u32) // next_track_ID
        })?;
        for item in &data.items {
            if item.samples().len() != 0 {
                let track = Track {
                    item,
                    data,
                    settings,
                    times,
                    durations,
                };
                w.write_box(b"trak", |w| track.write(w, places))?;
            }
        }
        Ok(())
    })
}

fn write_times(w: &mut FileWriter, times: Times) -> Result<(), avifResult> {
    w.write_u64(times.creation)?;
    w.write_u64(times.modification)
}

fn write_matrix(w: &mut FileWriter) -> Result<(), avifResult> {
    UNITY_MATRIX
        .iter()
        .try_for_each(|value| w.write_u32(*value))
}

/// All images of an item with more than one sample.
struct Track<'a> {
    item: &'a Item,
    data: &'a EncoderData,
    settings: &'a FileSettings,
    times: Times,
    durations: Durations,
}

impl Track<'_> {
    fn image(&self) -> ImageView<'_> {
        self.data.metadata.view()
    }

    fn write(&self, w: &mut FileWriter, places: &mut OffsetPlaces) -> Result<(), avifResult> {
        let is_alpha = self.item.category == AVIF_ITEM_ALPHA;
        let is_repeated = self.settings.repetition_count != 0;
        w.write_full_box(b"tkhd", (1, 1), |w| self.write_header(w))?;
        if let Some(reference) = self.item.reference {
            w.write_box(b"tref", |w| {
                w.write_box(&reference.kind, |w| w.write_u32(reference.to_id))
            })?;
        }
        w.write_box(b"edts", |w| {
            w.write_full_box(b"elst", (1, is_repeated.into()), |w| {
                w.write_u32(1)?; // entry_count
                w.write_u64(self.durations.once)?;
                w.write_u64(0)?; // media_time
                w.write_u16(1)?; // media_rate_integer
                w.write_u16(0) // media_rate_fraction
            })
        })?;
        if !is_alpha {
            self.write_meta(w, places)?;
        }
        w.write_box(b"mdia", |w| {
            w.write_full_box(b"mdhd", (1, 0), |w| {
                write_times(w, self.times)?;
                w.write_u32(self.settings.timescale as u32)?;
                w.write_u64(self.durations.once)?;
                w.write_u16(21956)?; // language: und
                w.write_u16(0) // pre_defined
            })?;
            write_handler(w, if is_alpha { b"auxv" } else { b"pict" })?;
            w.write_box(b"minf", |w| {
                w.write_full_box(b"vmhd", (0, 1), |w| w.write_zeros(8))?;
                w.write_box(b"dinf", |w| {
                    w.write_full_box(b"dref", (0, 0), |w| {
                        w.write_u32(1)?; // entry_count
                                         // The flag says that the samples are in the same file.
                        w.write_full_box(b"url ", (0, 1), |_| Ok(()))
                    })
                })?;
                w.write_box(b"stbl", |w| self.write_sample_table(w, places))
            })
        })
    }

    fn write_header(&self, w: &mut FileWriter) -> Result<(), avifResult> {
        let (width, height) = self.image().size();
        write_times(w, self.times)?;
        w.write_u32(self.item.id)?; // track_ID
        w.write_u32(0)?; // reserved
        w.write_u64(self.durations.with_repetitions)?;
        w.write_zeros(8)?; // reserved
        w.write_zeros(8)?; // layer, alternate_group, volume, reserved
        write_matrix(w)?;
        w.write_u32(width << 16)?;
        w.write_u32(height << 16)
    }

    /// The items without a reference here belong to the whole track.
    fn write_meta(&self, w: &mut FileWriter, places: &mut OffsetPlaces) -> Result<(), avifResult> {
        let mut items = vec_with_capacity(self.data.items.len())?;
        let all_items = self.data.items.iter();
        items.extend(all_items.filter(|item| item.coded_image().is_none()));
        let Some(last) = items.last() else {
            return Ok(());
        };
        if items.iter().any(|item| item.is_hidden) {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        let ids = IdFormat::new(last.id, items.len());
        w.write_full_box(b"meta", (0, 0), |w| {
            write_handler(w, b"pict")?;
            write_item_locations(w, &items, ids, places)?;
            write_item_infos(w, &items, ids)
        })
    }

    fn write_sample_table(
        &self,
        w: &mut FileWriter,
        places: &mut OffsetPlaces,
    ) -> Result<(), avifResult> {
        let samples = self.item.samples();
        let sample_count = samples.len() as u32;
        w.write_full_box(b"stsd", (0, 0), |w| {
            w.write_u32(1)?; // entry_count
            w.write_box(b"av01", |w| self.write_sample_entry(w))
        })?;
        w.write_full_box(b"stts", (0, 0), |w| {
            // Consecutive samples with the same duration share an entry.
            let entries = self.data.durations.chunk_by(|a, b| a == b);
            w.write_u32(entries.clone().count() as u32)?;
            for entry in entries {
                w.write_u32(entry.len() as u32)?;
                w.write_u32(entry[0] as u32)?;
            }
            Ok(())
        })?;
        w.write_full_box(b"stsc", (0, 0), |w| {
            w.write_u32(1)?; // entry_count
            w.write_u32(1)?; // first_chunk
            w.write_u32(sample_count)?; // samples_per_chunk
            w.write_u32(1) // sample_description_index
        })?;
        w.write_full_box(b"stsz", (0, 0), |w| {
            w.write_u32(0)?; // sample_size
            w.write_u32(sample_count)?;
            let mut sizes = samples.clone().map(|sample| sample.data.len() as u32);
            sizes.try_for_each(|size| w.write_u32(size))
        })?;
        w.write_full_box(b"stco", (0, 0), |w| {
            w.write_u32(1)?; // entry_count
            places.write(w, self.item)
        })?;
        // Without this box, all samples are sync samples.
        if samples.clone().any(|sample| !sample.is_sync) {
            let numbers = (1..)
                .zip(samples)
                .filter(|(_, sample)| sample.is_sync)
                .map(|(number, _)| number);
            w.write_full_box(b"stss", (0, 0), |w| {
                w.write_u32(numbers.clone().count() as u32)?;
                numbers.clone().try_for_each(|number| w.write_u32(number))
            })?;
        }
        Ok(())
    }

    fn write_sample_entry(&self, w: &mut FileWriter) -> Result<(), avifResult> {
        const COMPRESSOR_NAME: &[u8] = b"\x0aAOM Coding";

        let (width, height) = self.image().size();
        w.write_zeros(6)?; // reserved
        w.write_u16(1)?; // data_reference_index
        w.write_zeros(16)?; // pre_defined, reserved
        w.write_u16(width as u16)?;
        w.write_u16(height as u16)?;
        w.write_u32(0x0048_0000)?; // horizresolution
        w.write_u32(0x0048_0000)?; // vertresolution
        w.write_u32(0)?; // reserved
        w.write_u16(1)?; // frame_count
        w.write(COMPRESSOR_NAME)?;
        w.write_zeros(32 - COMPRESSOR_NAME.len())?;
        w.write_u16(0x0018)?; // depth
        w.write_u16(0xffff)?; // pre_defined
        if let Some(configuration) = self.item.configuration()? {
            w.write(&codec_configuration(&configuration)?)?;
        }
        if self.item.category == AVIF_ITEM_COLOR {
            // The C code passes null instead of the stream for some of the properties.
            write_track_properties(self.image(), &mut |property| w.write(&property.bytes))?;
        }
        w.write_full_box(b"ccst", (0, 0), |w| {
            w.write_bits(0, 1)?; // all_ref_pics_intra
            w.write_bits(1, 1)?; // intra_pred_used
            w.write_bits(15, 4)?; // max_ref_per_pic
            w.write_bits(0, 26) // reserved
        })?;
        if self.item.category == AVIF_ITEM_ALPHA {
            w.write(&auxiliary_type(b"auxi")?)?;
        }
        Ok(())
    }
}

/// The content of the `mdat` box, and how much of it belongs to which images.
#[derive(Default)]
struct MediaData {
    /// The offset in the file
    start: usize,
    color_size: usize,
    alpha_size: usize,
    gain_map_size: usize,
}

/// The order of the items in the file. A reader needs the metadata first, and alpha before
/// color, see <https://github.com/AOMediaCodec/libavif/issues/287>.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Metadata,
    AlphaAndGainMap,
    Other,
}

impl Pass {
    const ALL: [Self; 3] = [Self::Metadata, Self::AlphaAndGainMap, Self::Other];

    fn of(item: &Item) -> Self {
        match &item.item_type {
            b"mime" | b"Exif" | b"tmap" => Self::Metadata,
            _ if is_alpha(item.category) || item.category == AVIF_ITEM_GAIN_MAP => {
                Self::AlphaAndGainMap
            }
            _ => Self::Other,
        }
    }
}

impl MediaData {
    fn write(
        &mut self,
        w: &mut FileWriter,
        items: &[Item],
        is_layered: bool,
        places: &mut OffsetPlaces,
    ) -> Result<(), avifResult> {
        let mut layered_alpha = Vec::new();
        let mut layered_color = Vec::new();
        for pass in Pass::ALL {
            for item in items.iter().filter(|item| Pass::of(item) == pass) {
                let samples = item.samples();
                let offset = match &item.content {
                    Content::Payload(payload) if payload.is_empty() => continue,
                    Content::Payload(payload) => match self.find(w, payload) {
                        Some(offset) => offset,
                        None => {
                            let offset = w.offset;
                            w.write(payload)?;
                            offset
                        }
                    },
                    Content::Image(_) if samples.len() == 0 => continue,
                    Content::Image(_) if is_layered => {
                        if samples.len() != places.of(item).len() {
                            return Err(AVIF_RESULT_INTERNAL_ERROR);
                        }
                        let layered = if is_alpha(item.category) {
                            &mut layered_alpha
                        } else {
                            &mut layered_color
                        };
                        push(layered, item)?;
                        continue;
                    }
                    Content::Image(_) => self.write_samples(w, item)?,
                };
                for place in places.of(item) {
                    w.overwrite_u32(*place, offset as u32);
                }
            }
        }
        self.write_layers(w, &layered_alpha, &layered_color, places)
    }

    /// Writes all samples of an item one after the other, and returns the offset of the first.
    fn write_samples(&mut self, w: &mut FileWriter, item: &Item) -> Result<usize, avifResult> {
        let samples = item.samples();
        if samples.len() == 1 {
            // More samples would not be next to each other.
            let same = samples
                .clone()
                .next()
                .map(|sample| self.find(w, sample.data));
            if let Some(offset) = same.flatten() {
                return Ok(offset);
            }
        }
        let offset = w.offset;
        for sample in samples {
            w.write(sample.data)?;
            match item.category {
                category if is_alpha(category) => self.alpha_size += sample.data.len(),
                AVIF_ITEM_COLOR => self.color_size += sample.data.len(),
                AVIF_ITEM_GAIN_MAP => self.gain_map_size += sample.data.len(),
                _ => {}
            }
        }
        Ok(offset)
    }

    /// Writes the first layers of all images, then the second ones, and so on. For each cell,
    /// alpha comes before color.
    fn write_layers(
        &mut self,
        w: &mut FileWriter,
        alpha: &[&Item],
        color: &[&Item],
        places: &mut OffsetPlaces,
    ) -> Result<(), avifResult> {
        let items = alpha.iter().chain(color);
        let layer_count = items.map(|item| item.samples().len()).max().unwrap_or(0);
        for layer in 0..layer_count {
            for index in 0..alpha.len().max(color.len()) {
                for (items, size) in [(alpha, &mut self.alpha_size), (color, &mut self.color_size)]
                {
                    let Some(item) = items.get(index) else {
                        continue;
                    };
                    let Some(EncodedSample { data, .. }) = item.samples().nth(layer) else {
                        continue;
                    };
                    let offset = match find(w, self.start, data) {
                        Some(offset) => offset,
                        None => {
                            let offset = w.offset;
                            w.write(data)?;
                            *size += data.len();
                            offset
                        }
                    };
                    w.overwrite_u32(places.of(item)[layer], offset as u32);
                }
            }
        }
        if layer_count > AVIF_MAX_AV1_LAYER_COUNT as usize {
            return Err(AVIF_RESULT_INTERNAL_ERROR);
        }
        Ok(())
    }

    fn find(&self, w: &FileWriter, data: &[u8]) -> Option<usize> {
        find(w, self.start, data)
    }
}

/// The offset of the same data in the file, not before `start`. So equal images need the space
/// only once.
fn find(w: &FileWriter, start: usize, data: &[u8]) -> Option<usize> {
    if data.is_empty() {
        return Some(start);
    }
    let mut windows = w.written()[start..].windows(data.len());
    Some(start + windows.position(|window| window == data)?)
}
