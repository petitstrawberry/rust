use std::io::Cursor;

use super::*;

fn image(class: u8, machine: u16, kind: u16) -> Vec<u8> {
    let mut bytes = vec![0; 128];
    bytes[..7].copy_from_slice(&[0x7f, b'E', b'L', b'F', class, 1, 1]);
    bytes[16..18].copy_from_slice(&kind.to_le_bytes());
    bytes[18..20].copy_from_slice(&machine.to_le_bytes());
    bytes[100] = 42;
    bytes
}

#[test]
fn marks_only_osabi_for_native_executables_and_dsos() {
    for (class, machine) in [(2, 62), (2, 183), (2, 243), (1, 243)] {
        for kind in [2, 3] {
            for osabi in [0, 3, 83] {
                let mut expected = image(class, machine, kind);
                expected[7] = osabi;
                let mut cursor = Cursor::new(expected.clone());
                mark_header(&mut cursor, class, machine).unwrap();
                expected[7] = 83;
                assert_eq!(cursor.into_inner(), expected);
            }
        }
    }
}

#[test]
fn rejects_wrong_architecture_objects_and_foreign_abi_without_writing() {
    let mut foreign = image(2, 183, 3);
    foreign[7] = 9; // ELFOSABI_FREEBSD remains incompatible.
    for original in [image(2, 243, 2), image(2, 183, 1), foreign, vec![0; 8]] {
        let mut cursor = Cursor::new(original.clone());
        assert!(mark_header(&mut cursor, 2, 183).is_err());
        assert_eq!(cursor.into_inner(), original);
    }
}

#[test]
fn accepts_only_resident_loader_imports_and_preserves_other_diagnostics() {
    let mut output = String::new();
    for symbol in LOADER_SYMBOLS {
        output.push_str(&format!(
            "rust-lld: warning: undefined symbol: {symbol}\n>>> referenced by input.o\n\n"
        ));
    }
    output.push_str("rust-lld: warning: unrelated warning\n>>> its reference\n");
    assert_eq!(
        filter_loader_diagnostics(output.as_bytes()).unwrap(),
        b"rust-lld: warning: unrelated warning\n>>> its reference\n"
    );
}

#[test]
fn unknown_and_hidden_symbols_remain_errors() {
    for diagnostic in [
        "rust-lld: warning: undefined symbol: missing_application_function\n",
        "rust-lld: warning: undefined hidden symbol: dlopen\n",
        "rust-lld: warning: undefined symbol: dlopen@VERSION\n",
        "rust-lld: warning: undefined symbol: dlopen\n>>> reference\n\
         rust-lld: warning: undefined symbol: missing_application_function\n",
    ] {
        assert!(filter_loader_diagnostics(diagnostic.as_bytes()).is_err());
    }
}
