#!/usr/bin/env python3
"""Unit tests for tools/check_aom_faults.py (issue #144)."""
from pathlib import Path
import sys
import tempfile
import unittest

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / 'tools'))
import check_aom_faults as subject


def make_result(**overrides):
    base = {
        'init': 0,
        'control': 0,
        'operation': 0,
        'destroy': 0,
        'calls': 10,
        'failures': 0,
        'live': 0,
        'live_bytes': 0,
        'unknown_frees': 0,
        'main_alloc_calls': 10,
        'thread_alloc_calls': 0,
        'detail': '',
    }
    base.update(overrides)
    return base


class AomFaultsToolTest(unittest.TestCase):
    def test_select_modes_covers_single_and_multithreaded_sets(self):
        self.assertEqual(
            subject.select_modes(False, 'single'),
            ['encoder', 'decoder'],
        )
        self.assertEqual(
            subject.select_modes(False, 'mt'),
            ['mt-encoder', 'mt-decoder', 'mt-inter-encoder', 'tune-iq-mt-encoder'],
        )
        self.assertEqual(
            subject.select_modes(False, 'all'),
            ['encoder', 'decoder', 'mt-encoder', 'mt-decoder', 'mt-inter-encoder', 'tune-iq-mt-encoder'],
        )
        self.assertEqual(
            subject.select_modes(True, 'all'),
            ['encoder', 'decoder', 'mt-encoder', 'mt-decoder', 'mt-inter-encoder'],
        )
        self.assertEqual(
            subject.select_modes(False, 'all', ['mt-decoder', 'mt-encoder', 'mt-decoder']),
            ['mt-decoder', 'mt-encoder'],
        )
        with self.assertRaises(SystemExit):
            subject.select_modes(False, 'all', ['not-a-real-mode'])

    def test_select_thread_hooks(self):
        self.assertEqual(
            subject.select_thread_hooks('all'),
            ['pthread_create', 'pthread_attr_init'],
        )
        self.assertEqual(subject.select_thread_hooks('pthread_create'), ['pthread_create'])
        self.assertEqual(subject.select_thread_hooks('pthread_attr_init'), ['pthread_attr_init'])
        with self.assertRaises(SystemExit):
            subject.select_thread_hooks('pthread_mutex_init')

    def test_resolve_alloc_scope_auto_uses_main_for_mt_encoders(self):
        self.assertEqual(subject.resolve_alloc_scope('encoder', 'auto'), 'all')
        self.assertEqual(subject.resolve_alloc_scope('decoder', 'auto'), 'all')
        self.assertEqual(subject.resolve_alloc_scope('mt-decoder', 'auto'), 'all')
        self.assertEqual(subject.resolve_alloc_scope('mt-encoder', 'auto'), 'main')
        self.assertEqual(subject.resolve_alloc_scope('mt-inter-encoder', 'auto'), 'main')
        self.assertEqual(subject.resolve_alloc_scope('tune-iq-mt-encoder', 'auto'), 'main')
        self.assertEqual(subject.resolve_alloc_scope('mt-encoder', 'worker'), 'worker')

    def test_find_objcopy_prefers_env_override_on_darwin(self):
        with tempfile.TemporaryDirectory() as tmp:
            prefix = Path(tmp) / 'custom-llvm'
            binary = prefix / 'bin' / 'llvm-objcopy'
            binary.parent.mkdir(parents=True)
            binary.write_text('#!/bin/sh\n')
            found, resolved_prefix = subject.find_objcopy(
                darwin=True,
                root=Path(tmp),
                env={'LIBAVIF_RS_LLVM_PREFIX': str(prefix)},
            )
            self.assertEqual(found, str(binary))
            self.assertEqual(resolved_prefix, prefix)

    def test_validate_baseline_enforces_parity_and_zero_leaks(self):
        ok = make_result(calls=34)
        subject.validate_baseline('decoder', [ok, dict(ok)], ['c', 'rust'], multithreaded=False)

        # Multi-threaded encoder baseline allows scheduler-dependent thread_alloc_calls
        # while still enforcing exact codec status and zero leaks.
        mt_c = make_result(calls=856, main_alloc_calls=856, thread_alloc_calls=1797)
        mt_r = make_result(calls=857, main_alloc_calls=857, thread_alloc_calls=1200)
        subject.validate_baseline('mt-encoder', [mt_c, mt_r], ['c', 'rust'], multithreaded=True)

        # Single-threaded baseline rejects any call-count divergence.
        with self.assertRaises(SystemExit):
            subject.validate_baseline(
                'encoder',
                [make_result(calls=269), make_result(calls=270)],
                ['c', 'rust'],
                multithreaded=False,
            )

        # Any leak on baseline fails closed.
        with self.assertRaises(SystemExit):
            subject.validate_baseline(
                'mt-decoder',
                [make_result(calls=95, live=1, live_bytes=64)],
                ['rust'],
                multithreaded=True,
            )

    def test_validate_fault_record_distinguishes_known_upstream_leak_from_unexpected_leak(self):
        clean_oom = make_result(operation=2, failures=1, detail='Failed to allocate frame')
        self.assertEqual(
            subject.validate_fault_record(
                'mt-decoder', 12, [clean_oom, dict(clean_oom)], ['c', 'rust'], multithreaded=True
            ),
            'ok',
        )

        # Documented upstream libaom 3.15.2 av1_row_mt_mem_alloc partial-tile-loop OOM leak
        # is explicitly classified only when paired C and Rust match identically.
        upstream_leak = make_result(
            operation=2,
            failures=1,
            live=1,
            live_bytes=87,
            detail='Failed to allocate row_mt_sync->cond_',
        )
        self.assertEqual(
            subject.validate_fault_record(
                'mt-encoder',
                222,
                [upstream_leak, dict(upstream_leak)],
                ['c', 'rust'],
                multithreaded=True,
            ),
            'known_upstream_leak',
        )

        # Debug builds append ` at <file>:<line>` to `aom_internal_error` details
        # (including Windows paths and paths with spaces) for the known ethread.c sites.
        for debug_detail in (
            'Failed to allocate row_mt_sync->cond_ at upstream/aom/av1/encoder/ethread.c:192',
            r'Failed to allocate row_mt_sync->cond_ at C:\src\ethread.c:192',
            r'Failed to allocate row_mt_sync->cond_ at C:\build dir\av1\encoder\ethread.c:192',
            'Failed to allocate row_mt_sync->cond_ at /src/build at home/ethread.c:192',
            r'Failed to allocate row_mt_sync->cond_ at C:\build at home\ethread.c:192',
        ):
            debug_upstream_leak = dict(upstream_leak, live_bytes=63, detail=debug_detail)
            self.assertEqual(
                subject.validate_fault_record(
                    'mt-encoder',
                    222,
                    [debug_upstream_leak, dict(debug_upstream_leak)],
                    ['c', 'rust'],
                    multithreaded=True,
                ),
                'known_upstream_leak',
            )

        # Unrelated files, malformed suffixes, or different line numbers must NOT
        # be misclassified as the known upstream row-mt leak.
        for bad_detail in (
            'Failed to allocate row_mt_sync->cond_ at unrelated.c:192',
            'Failed to allocate row_mt_sync->cond_ at unexpected:192',
            'Failed to allocate row_mt_sync->cond_ at upstream/aom/av1/encoder/ethread.c:999',
        ):
            bad_leak = dict(upstream_leak, live_bytes=63, detail=bad_detail)
            with self.assertRaises(SystemExit):
                subject.validate_fault_record(
                    'mt-encoder',
                    222,
                    [bad_leak, dict(bad_leak)],
                    ['c', 'rust'],
                    multithreaded=True,
                )

        # Arbitrary trailing text that is not a file:line suffix must still fail hard.
        bogus_suffix_leak = dict(
            upstream_leak,
            detail='Failed to allocate row_mt_sync->cond_ at unexpected',
        )
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                222,
                [bogus_suffix_leak, dict(bogus_suffix_leak)],
                ['c', 'rust'],
                multithreaded=True,
            )

        # Mismatched leak bytes between C and Rust still fail hard.
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                222,
                [upstream_leak, dict(upstream_leak, live_bytes=128)],
                ['c', 'rust'],
                multithreaded=True,
            )

        # Any leak outside the documented av1_row_mt_mem_alloc details fails hard.
        unexpected_leak = make_result(
            operation=2,
            failures=1,
            live=1,
            live_bytes=64,
            detail='Failed to allocate worker buffer',
        )
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                100,
                [unexpected_leak],
                ['rust'],
                multithreaded=True,
            )

        # Any leak in thread-creation failure mode fails hard.
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                2,
                [make_result(operation=2, failures=1, live=1, live_bytes=64,
                             detail='Failed to allocate row_mt_sync->cond_')],
                ['rust'],
                thread_failures=True,
                multithreaded=True,
            )

    def test_validate_fault_record_rejects_unreached_single_threaded_site(self):
        unreached = make_result(calls=5, failures=0)
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'encoder', 6, [unreached], ['rust'], multithreaded=False
            )
        # Multi-threaded encoder work-queue tail site is explicitly classified.
        self.assertEqual(
            subject.validate_fault_record(
                'mt-encoder', 857, [make_result(calls=856, failures=0)], ['rust'], multithreaded=True
            ),
            'unreached_tail',
        )
        # Mixed work-queue tail: early side succeeded cleanly, tail side injected 1 fault and errored.
        early_clean = make_result(calls=856, failures=0)
        tail_err = make_result(calls=857, failures=1, operation=2, detail='Failed to allocate buffer')
        self.assertEqual(
            subject.validate_fault_record(
                'mt-encoder', 857, [early_clean, tail_err], ['c', 'rust'], multithreaded=True
            ),
            'unreached_tail',
        )
        # Mixed tail rejects a silent success (operation=0) or missing fault on the tail side,
        # and rejects an unexpected error on the early side.
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                857,
                [early_clean, make_result(calls=857, failures=1, operation=0)],
                ['c', 'rust'],
                multithreaded=True,
            )
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                857,
                [early_clean, make_result(calls=857, failures=0, operation=2)],
                ['c', 'rust'],
                multithreaded=True,
            )
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-encoder',
                857,
                [make_result(calls=856, failures=0, operation=2), tail_err],
                ['c', 'rust'],
                multithreaded=True,
            )

    def test_validate_fault_record_handles_mt_inter_worker_split_shift_strictly(self):
        c_val = make_result(
            operation=2, failures=1, calls=900, main_alloc_calls=900,
            thread_alloc_calls=1797, detail='Failed to allocate lf_sync->cond_[j]'
        )
        r_val = make_result(
            operation=2, failures=1, calls=900, main_alloc_calls=900,
            thread_alloc_calls=1796, detail='Failed to allocate lf_sync->mutex_[j]'
        )
        # Allowed when worker participation shifted in mt-inter-encoder with identical status & 0 leaks.
        self.assertEqual(
            subject.validate_fault_record(
                'mt-inter-encoder', 900, [c_val, r_val], ['c', 'rust'], multithreaded=True
            ),
            'ok',
        )
        # Rejected when worker participation was identical (real detail divergence).
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-inter-encoder',
                900,
                [c_val, dict(r_val, thread_alloc_calls=1797)],
                ['c', 'rust'],
                multithreaded=True,
            )
        # Rejected when status codes differ for non-bitstream-packing sites even if worker participation shifted.
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-inter-encoder',
                900,
                [c_val, dict(r_val, operation=1)],
                ['c', 'rust'],
                multithreaded=True,
            )
        # Allowed when worker split shifts across bitstream packing (`Error writing modes`
        # returns AOM_CODEC_ERROR=1 while adjacent allocations return AOM_CODEC_MEM_ERROR=2)
        # and both implementations remain leak-free.
        pack_c = make_result(
            operation=2, failures=1, calls=1536, main_alloc_calls=1536,
            thread_alloc_calls=3406, detail='Failed to allocate PICK_MODE_CONTEXT'
        )
        pack_r = make_result(
            operation=1, failures=1, calls=1536, main_alloc_calls=1536,
            thread_alloc_calls=3410, detail='Error writing modes'
        )
        self.assertEqual(
            subject.validate_fault_record(
                'mt-inter-encoder', 1536, [pack_c, pack_r], ['c', 'rust'], multithreaded=True
            ),
            'ok',
        )
        # Still rejected if worker participation did not shift.
        with self.assertRaises(SystemExit):
            subject.validate_fault_record(
                'mt-inter-encoder',
                1536,
                [pack_c, dict(pack_r, thread_alloc_calls=3406)],
                ['c', 'rust'],
                multithreaded=True,
            )


if __name__ == '__main__':
    unittest.main()
