use crate::spec::{
    Arch, Cc, LinkerFlavor, Lld, Os, PanicStrategy, RelocModel, StackProbeType, Target,
    TargetMetadata, TargetOptions,
};

pub(crate) fn target() -> Target {
    Target {
        llvm_target: "x86_64-unknown-scarlet".into(),
        metadata: TargetMetadata {
            description: Some("Scarlet Native x86-64 (baseline ISA with SSE2)".into()),
            tier: Some(3),
            host_tools: Some(true),
            std: Some(true),
        },
        pointer_width: 64,
        data_layout:
            "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128".into(),
        arch: Arch::X86_64,
        options: TargetOptions {
            os: Os::Scarlet,
            pre_link_objects: crate::spec::crt_objects::pre_scarlet(),
            linker_flavor: LinkerFlavor::Gnu(Cc::No, Lld::Yes),
            linker: Some("rust-lld".into()),
            pre_link_args: TargetOptions::link_args(
                LinkerFlavor::Gnu(Cc::No, Lld::No),
                &["--dynamic-linker=/bin/scarlet-ld"],
            ),
            cpu: "x86-64".into(),
            plt_by_default: false,
            relocation_model: RelocModel::Pic,
            dynamic_linking: true,
            position_independent_executables: true,
            crt_static_respected: true,
            max_atomic_width: Some(64),
            stack_probes: StackProbeType::Inline,
            panic_strategy: PanicStrategy::Abort,
            main_needs_argc_argv: true,
            // Scarlet does not currently populate ELF native TLS blocks for each
            // thread. std uses its OS-level TLS backend instead.
            has_thread_local: false,
            default_uwtable: true,
            ..Default::default()
        },
    }
}
