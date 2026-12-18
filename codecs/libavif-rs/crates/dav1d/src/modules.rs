// Owned single-tree dav1d 1.5.4 modules (issue #627).
pub mod common {
    #[path = "cdf.rs"] pub mod r#cdf;
    #[path = "cpu.rs"] pub mod r#cpu;
    #[path = "ctx.rs"] pub mod r#ctx;
    #[path = "data.rs"] pub mod r#data;
    #[path = "decode.rs"] pub mod r#decode;
    #[path = "dequant_tables.rs"] pub mod r#dequant_tables;
    #[path = "getbits.rs"] pub mod r#getbits;
    #[path = "intra_edge.rs"] pub mod r#intra_edge;
    #[path = "itx_1d.rs"] pub mod r#itx_1d;
    #[path = "lf_mask.rs"] pub mod r#lf_mask;
    #[path = "lib.rs"] pub mod r#decoder;
    #[path = "log.rs"] pub mod r#log;
    #[path = "mem.rs"] pub mod r#mem;
    #[path = "msac.rs"] pub mod r#msac;
    #[path = "obu.rs"] pub mod r#obu;
    #[path = "pal.rs"] pub mod r#pal;
    #[path = "picture.rs"] pub mod r#picture;
    #[path = "qm.rs"] pub mod r#qm;
    #[path = "ref.rs"] pub mod r#ref;
    #[path = "refmvs.rs"] pub mod r#refmvs;
    #[path = "scan.rs"] pub mod r#scan;
    #[path = "tables.rs"] pub mod r#tables;
    #[path = "thread_task.rs"] pub mod r#thread_task;
    #[path = "warpmv.rs"] pub mod r#warpmv;
    #[path = "wedge.rs"] pub mod r#wedge;
}
pub mod b8 {
    #[path = "cdef_apply_tmpl.rs"] pub mod r#cdef_apply_tmpl;
    #[path = "cdef_tmpl.rs"] pub mod r#cdef_tmpl;
    #[path = "fg_apply_tmpl.rs"] pub mod r#fg_apply_tmpl;
    #[path = "filmgrain_tmpl.rs"] pub mod r#filmgrain_tmpl;
    #[path = "ipred_prepare_tmpl.rs"] pub mod r#ipred_prepare_tmpl;
    #[path = "ipred_tmpl.rs"] pub mod r#ipred_tmpl;
    #[path = "itx_tmpl.rs"] pub mod r#itx_tmpl;
    #[path = "lf_apply_tmpl.rs"] pub mod r#lf_apply_tmpl;
    #[path = "loopfilter_tmpl.rs"] pub mod r#loopfilter_tmpl;
    #[path = "looprestoration_tmpl.rs"] pub mod r#looprestoration_tmpl;
    #[path = "lr_apply_tmpl.rs"] pub mod r#lr_apply_tmpl;
    #[path = "mc_tmpl.rs"] pub mod r#mc_tmpl;
    #[path = "recon_tmpl.rs"] pub mod r#recon_tmpl;
}
pub mod b16 {
    #[path = "cdef_apply_tmpl.rs"] pub mod r#cdef_apply_tmpl;
    #[path = "cdef_tmpl.rs"] pub mod r#cdef_tmpl;
    #[path = "fg_apply_tmpl.rs"] pub mod r#fg_apply_tmpl;
    #[path = "filmgrain_tmpl.rs"] pub mod r#filmgrain_tmpl;
    #[path = "ipred_prepare_tmpl.rs"] pub mod r#ipred_prepare_tmpl;
    #[path = "ipred_tmpl.rs"] pub mod r#ipred_tmpl;
    #[path = "itx_tmpl.rs"] pub mod r#itx_tmpl;
    #[path = "lf_apply_tmpl.rs"] pub mod r#lf_apply_tmpl;
    #[path = "loopfilter_tmpl.rs"] pub mod r#loopfilter_tmpl;
    #[path = "looprestoration_tmpl.rs"] pub mod r#looprestoration_tmpl;
    #[path = "lr_apply_tmpl.rs"] pub mod r#lr_apply_tmpl;
    #[path = "mc_tmpl.rs"] pub mod r#mc_tmpl;
    #[path = "recon_tmpl.rs"] pub mod r#recon_tmpl;
}
