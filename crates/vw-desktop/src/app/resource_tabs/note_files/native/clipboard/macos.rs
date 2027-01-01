use super::{READ, SelectedContent, WRITE, image_format};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, ClassType, msg_send};
use objc2_app_kit::{
    NSAttributedStringAppKitDocumentFormats, NSAttributedStringAttachmentConveniences,
    NSDocumentTypeDocumentAttribute, NSPasteboard, NSPasteboardItem, NSPasteboardTypeHTML,
    NSPasteboardTypeRTFD, NSPasteboardTypeString, NSRTFDTextDocumentType, NSTextAttachment,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSData, NSDictionary, NSFileWrapper, NSMutableAttributedString,
    NSRange, NSString,
};
use std::collections::HashMap;

pub(super) fn write(
    selected: &SelectedContent,
    images: &HashMap<String, Vec<u8>>,
    html: &str,
    text: &str,
) -> Result<(), &'static str> {
    autoreleasepool(|_| {
        let rtfd = rtfd(selected, images)?;
        let item = NSPasteboardItem::new();
        // SAFETY: These are AppKit's standard pasteboard type constants.
        let ready = unsafe {
            item.setData_forType(&rtfd, NSPasteboardTypeRTFD)
                && item.setData_forType(&NSData::with_bytes(html.as_bytes()), NSPasteboardTypeHTML)
                && item.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
        };
        if !ready {
            return Err(WRITE);
        }
        let items = NSArray::from_slice(&[ProtocolObject::from_ref(&*item)]);
        // Like arboard, handle a nil pasteboard when the process has no GUI session.
        // SAFETY: generalPasteboard returns a possibly nil NSPasteboard.
        let board: Option<Retained<NSPasteboard>> =
            unsafe { msg_send![NSPasteboard::class(), generalPasteboard] };
        let board = board.ok_or(WRITE)?;
        board.clearContents();
        board.writeObjects(&items).then_some(()).ok_or(WRITE)
    })
}

fn rtfd(
    selected: &SelectedContent,
    images: &HashMap<String, Vec<u8>>,
) -> Result<Retained<NSData>, &'static str> {
    let content = NSMutableAttributedString::new();
    let append = |part: &str| {
        let text = NSAttributedString::initWithString(
            NSAttributedString::alloc(),
            &NSString::from_str(part),
        );
        content.appendAttributedString(&text);
    };
    let mut offset = 0;
    for (index, (range, id)) in selected.images.iter().enumerate() {
        append(selected.text.get(offset..range.start).ok_or(READ)?);
        let bytes = images.get(id).ok_or(READ)?;
        let format = image_format(bytes)?;
        let extension = format.extensions_str().first().ok_or(READ)?;
        let wrapper = NSFileWrapper::initRegularFileWithContents(
            NSFileWrapper::alloc(),
            &NSData::with_bytes(bytes),
        );
        let name = NSString::from_str(&format!("image-{}.{extension}", index + 1));
        wrapper.setPreferredFilename(Some(&name));
        let attachment =
            NSTextAttachment::initWithFileWrapper(NSTextAttachment::alloc(), Some(&wrapper));
        content.appendAttributedString(&NSAttributedString::attributedStringWithAttachment(
            &attachment,
        ));
        offset = range.end;
    }
    append(selected.text.get(offset..).ok_or(READ)?);
    // SAFETY: AppKit expects an NSString document type, and the range uses its UTF-16 length.
    unsafe {
        let options = NSDictionary::from_slices(
            &[NSDocumentTypeDocumentAttribute],
            &[NSRTFDTextDocumentType as &AnyObject],
        );
        content
            .RTFDFromRange_documentAttributes(NSRange::new(0, content.length()), &options)
            .ok_or(WRITE)
    }
}
