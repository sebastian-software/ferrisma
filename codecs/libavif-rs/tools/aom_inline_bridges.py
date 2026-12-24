"""Reviewed inline test subjects and the tests that use them.

The owned units export each subject as `port_aom_inline_<name>` behind the
`port-test-bridges` feature.
"""

# Each subject is explicitly reviewed in its original test. Native reference
# and fixture helpers in other test inputs keep their original bindings.
SUBJECTS = {
    'aom_mem_test.cc': ('aom_mem/aom_mem.h', ['aom_memset16']),
    'log2_test.cc': ('aom_ports/bitops.h', ['get_msb', 'aom_ceil_log2']),
    'av1_get_qmlevel_test.cc': ('av1/common/quant_common.h', ['aom_get_qmlevel', 'aom_get_qmlevel_allintra']),
    'intrabc_test.cc': ('av1/common/mvref_common.h', ['av1_is_dv_valid']),
    'block_test.cc': ('av1/common/blockd.h', ['get_partition_subsize']),
    'av1_common_int_test.cc': ('av1/common/av1_common_int.h', ['get_tx_size']),
    'boolcoder_test.cc': (['aom_dsp/bitreader.h', 'aom_dsp/bitwriter.h'], ['aom_read_', 'aom_write']),
    'scan_test.cc': ('av1/common/scan.h', ['get_default_scan']),
    'av1_fwd_txfm1d_test.cc': ('av1/common/av1_txfm.h', ['round_shift']),
}
FILTER = ('AomMemTest.*:Log2Test.*:GetQmLevelTest.*:IntrabcTest.DvValidation:'
          'BlockdTest.GetPartitionSubsize:AV1CommonInt.TestGetTxSize:'
          'AV1.TestBitIO:AV1.TestTell:AV1.TestHasOverflowed:Av1ScanTest.Dependency:'
          'av1_fwd_txfm1d.round_shift')
