//! Main-thread AppKit access. Only owned Rust bytes travel to the waiter.
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};

pub const LIMIT: usize = 32 * 1024 * 1024;
pub type Items = Vec<Vec<(String, Vec<u8>)>>;

pub fn read(board: &NSPasteboard, mut remaining: usize) -> Option<Items> {
    let mut items = Vec::new();
    for item in board.pasteboardItems()?.iter() {
        let mut formats = Vec::new();
        for name in item.types().iter() {
            if let Some(data) = item.dataForType(&name) {
                remaining = remaining.checked_sub(data.len())?;
                formats.push((name.to_string(), data.to_vec()));
            }
        }
        if !formats.is_empty() {
            items.push(formats);
        }
    }
    Some(items)
}

/// Build the objects first, then check ownership immediately before clearing.
pub fn write(board: &NSPasteboard, items: &Items, expected_count: isize) -> bool {
    write_formats(board, items, expected_count, |item, name, bytes| {
        item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(name))
    })
}

pub fn write_formats(
    board: &NSPasteboard,
    items: &Items,
    expected_count: isize,
    set: impl Fn(&NSPasteboardItem, &str, &[u8]) -> bool,
) -> bool {
    let mut objects = Vec::with_capacity(items.len());
    for formats in items {
        let item = NSPasteboardItem::new();
        let mut written = false;
        for (name, bytes) in formats {
            written |= set(&item, name, bytes);
        }
        if !written {
            continue;
        }
        objects.push(ProtocolObject::<dyn NSPasteboardWriting>::from_retained(
            item,
        ));
    }
    if board.changeCount() != expected_count {
        return true;
    }
    board.clearContents();
    if items.is_empty()
        || (!objects.is_empty() && board.writeObjects(&NSArray::from_retained_slice(&objects)))
    {
        return true;
    }
    let plain = NSString::from_str("public.utf8-plain-text");
    items
        .iter()
        .flatten()
        .find_map(|(name, bytes)| match name.as_str() {
            "public.utf8-plain-text" => String::from_utf8(bytes.clone()).ok(),
            "public.utf16-external-plain-text" => {
                let be = bytes.starts_with(&[0xfe, 0xff]);
                let units = bytes
                    .chunks_exact(2)
                    .map(|c| {
                        if be {
                            u16::from_be_bytes([c[0], c[1]])
                        } else {
                            u16::from_le_bytes([c[0], c[1]])
                        }
                    })
                    .collect::<Vec<_>>();
                String::from_utf16(&units)
                    .ok()
                    .map(|s| s.trim_start_matches('\u{feff}').to_owned())
            }
            _ => None,
        })
        .is_some_and(|text| board.setString_forType(&NSString::from_str(&text), &plain))
}
