pub fn big5(text: &str) -> Vec<u8> {
    text.split('\u{1b}')
        .map(|part| bbs_codec::encode_in(bbs_codec::Encoding::Big5Uao, part).unwrap())
        .collect::<Vec<_>>()
        .join(&0x1b)
}
