// Harmless shared in-memory fixture, compiled only into the two consumer test modules.
// No files, device handles, writer, actual directory or user data.
pub(super) fn residual_name_reports() -> [fadda_undelete::UndeleteScanReport; 2] {
    let mut fat = vec![0u8; 4096];
    fat[11..13].copy_from_slice(&512u16.to_le_bytes());
    fat[13] = 1;
    fat[14..16].copy_from_slice(&1u16.to_le_bytes());
    fat[16] = 1;
    fat[36..40].copy_from_slice(&1u32.to_le_bytes());
    fat[44..48].copy_from_slice(&2u32.to_le_bytes());
    fat[82..90].copy_from_slice(b"FAT32   ");
    for (idx, cluster) in [(0usize, 3u16), (1, 4)] {
        let off = 1024 + idx * 32;
        fat[off] = 0xE5;
        fat[off + 1..off + 8].copy_from_slice(b"HOTO   ");
        fat[off + 8..off + 11].copy_from_slice(b"JPG");
        fat[off + 11] = 0x20;
        fat[off + 26..off + 28].copy_from_slice(&cluster.to_le_bytes());
        fat[off + 28..off + 32].copy_from_slice(&12u32.to_le_bytes());
    }
    fat[1057] = 0x82; // Unknown OEM byte; not a guessed Unicode name.
    fat[1536..1548].fill(b'A');
    fat[2048..2060].fill(b'B');

    let mut exfat = vec![0u8; 4096];
    exfat[3..11].copy_from_slice(b"EXFAT   ");
    exfat[88..92].copy_from_slice(&2u32.to_le_bytes());
    exfat[96..100].copy_from_slice(&2u32.to_le_bytes());
    exfat[108] = 9;
    let names = ["تقرير.txt".encode_utf16().collect::<Vec<_>>(), vec![0xD800]];
    for (idx, words) in names.iter().enumerate() {
        let root = 1024 + idx * 96;
        let stream = root + 32;
        exfat[root] = 0x05;
        exfat[root + 1] = 2;
        exfat[stream] = 0x40;
        exfat[stream + 1] = 1;
        exfat[stream + 3] = words.len() as u8;
        exfat[stream + 8..stream + 16].copy_from_slice(&12u64.to_le_bytes());
        let cluster = 3u32 + idx as u32;
        exfat[stream + 20..stream + 24].copy_from_slice(&cluster.to_le_bytes());
        exfat[stream + 24..stream + 32].copy_from_slice(&12u64.to_le_bytes());
        exfat[root + 64] = 0x41;
        for (p, word) in words.iter().enumerate() {
            let off = root + 66 + p * 2;
            exfat[off..off + 2].copy_from_slice(&word.to_le_bytes());
        }
    }
    exfat[1536..1548].fill(b'C');
    exfat[2048..2060].fill(b'D');
    [
        fadda_undelete::scan_fat32_image("E", &fat, 10).unwrap(),
        fadda_undelete::scan_exfat_image("F", &exfat, 10).unwrap(),
    ]
}
