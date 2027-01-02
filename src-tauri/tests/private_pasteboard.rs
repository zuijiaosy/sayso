#[cfg(target_os = "macos")]
#[path = "../src/paste_tx/pasteboard.rs"]
mod pasteboard;

#[cfg(target_os = "macos")]
fn main() {
    use objc2_app_kit::NSPasteboard;
    let board = NSPasteboard::pasteboardWithUniqueName();
    let items = vec![
        vec![
            ("public.utf8-plain-text".into(), b"sample".to_vec()),
            // AppKit otherwise synthesizes this representation when reading.
            (
                "public.utf16-external-plain-text".into(),
                "\u{feff}sample"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            ),
            ("public.rtf".into(), br"{\rtf1 sample}".to_vec()),
        ],
        vec![("public.file-url".into(), b"file:///tmp/example".to_vec())],
    ];
    assert!(pasteboard::write(&board, &items, board.changeCount()));
    let saved = pasteboard::read(&board, pasteboard::LIMIT).unwrap();
    assert_eq!(saved, items);
    assert!(pasteboard::read(&board, 6).is_none());
    let previous_count = board.changeCount();
    let replacement = vec![vec![("org.sayso.test".into(), vec![1, 2, 3])]];
    assert!(pasteboard::write(&board, &replacement, previous_count));
    assert!(pasteboard::write(&board, &saved, previous_count));
    assert_eq!(
        pasteboard::read(&board, pasteboard::LIMIT),
        Some(replacement)
    );
    assert!(pasteboard::write(&board, &saved, board.changeCount()));
    assert_eq!(pasteboard::read(&board, pasteboard::LIMIT), Some(items));
    use objc2_foundation::{NSData, NSString};
    assert!(pasteboard::write_formats(
        &board,
        &saved,
        board.changeCount(),
        |item, name, bytes| {
            name != "public.rtf"
                && item.setData_forType(&NSData::with_bytes(bytes), &NSString::from_str(name))
        }
    ));
    let partial = pasteboard::read(&board, pasteboard::LIMIT).unwrap();
    assert_eq!(partial.len(), 2);
    assert_eq!(partial[1], saved[1]);
    assert!(partial[0].iter().all(|(name, _)| name != "public.rtf"));
    assert!(pasteboard::write_formats(
        &board,
        &saved,
        board.changeCount(),
        |_, _, _| false
    ));
    assert_eq!(
        board
            .stringForType(&NSString::from_str("public.utf8-plain-text"))
            .unwrap()
            .to_string(),
        "sample"
    );
    // SAFETY: release only this test's unique named board.
    unsafe {
        let _: () = objc2::msg_send![&*board, releaseGlobally];
    }
}
#[cfg(not(target_os = "macos"))]
fn main() {}
