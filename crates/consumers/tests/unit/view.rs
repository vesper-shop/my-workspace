use super::{Channel, ChannelView};

#[test]
fn lists_current_channels() {
    assert_eq!("memos".parse::<Channel>().unwrap(), Channel::Memos);
    assert_eq!("moment".parse::<Channel>().unwrap(), Channel::Moment);
    assert_eq!("knowledge".parse::<Channel>().unwrap(), Channel::Knowledge);
    assert!("archive".parse::<Channel>().is_err());
}

#[test]
fn serializes_cursors() {
    let view = ChannelView::Memos {
        memos: Vec::new(),
        next_cursor: Some("second-page".to_owned()),
    };
    let value = serde_json::to_value(view).expect("channel view should serialize");

    assert_eq!(value["nextCursor"], "second-page");
    assert!(value.get("next_cursor").is_none());
}

#[test]
fn serializes_gallery_contract() {
    let value = serde_json::to_value(ChannelView::Moment {
        photos: Vec::new(),
        total: 0,
    })
    .unwrap();
    assert_eq!(
        value,
        serde_json::json!({"channel": "moment", "photos": [], "total": 0})
    );
}
