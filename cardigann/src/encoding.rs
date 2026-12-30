//! Text in the encoding of an older site.

use std::borrow::Cow;

use encoding_rs::Encoding;
use unicode_normalization::UnicodeNormalization;

/// What the encoding lacks becomes the nearest it has, as in .NET: "é" is "e" in Cyrillic.
pub fn encode<'a>(encoding: &'static Encoding, text: &'a str) -> Cow<'a, [u8]> {
    let (bytes, _, lacking) = encoding.encode(text);
    if !lacking {
        return bytes;
    }
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        let near = [Some(c), plain(c), c.nfd().next()];
        let fits = near.into_iter().flatten().find_map(|c| {
            let c = c.to_string();
            let (bytes, _, lacking) = encoding.encode(&c);
            (!lacking).then(|| bytes.into_owned())
        });
        out.extend(fits.unwrap_or_else(|| b"?".to_vec()));
    }
    Cow::Owned(out)
}

fn plain(c: char) -> Option<char> {
    Some(match c {
        '\u{2010}'..='\u{2015}' => '-',
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        'Ł' => 'L',
        'ł' => 'l',
        'Ø' => 'O',
        'ø' => 'o',
        'Đ' => 'D',
        'đ' => 'd',
        _ => return None,
    })
}
