use super::*;

#[test]
fn owned_file_mapping_reads_from_start_and_outlives_file() {
    use std::io::Write;

    let name = format!("rustc-owned-mmap-{}", std::process::id());
    let path = std::env::temp_dir().join(name);
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    file.write_all(b"compiler metadata").unwrap();
    // SAFETY: This test alone owns the new file and will not mutate it.
    let mapping = unsafe { Mmap::map(file) }.unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(&*mapping, b"compiler metadata");
}

#[test]
fn owned_anonymous_mapping_has_initialized_length() {
    let mut mapping = MmapMut::map_anon(17).unwrap();
    assert_eq!(&*mapping, &[0; 17]);
    mapping[16] = 42;
    mapping.flush().unwrap();
    let mapping = mapping.make_read_only().unwrap();
    assert_eq!(mapping.len(), 17);
    assert_eq!(mapping[16], 42);
}
