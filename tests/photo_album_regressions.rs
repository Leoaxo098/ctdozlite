use zalo_rust::chat::{ChatMessage, MediaGroupLayout};
use zalo_rust::photo_album_layout::{
    album_columns, album_grid_width, album_row_plan, album_run_lengths, row_tile_widths,
    visible_tiles, ALBUM_GAP, ALBUM_SPLIT_GAP_MS, SMALL_ALBUM_MAX_W,
};

/// A photo from `user-1` in Zalo album `group`, slot `index` of `total`, sent at `ts`.
fn album_photo(group: &str, index: u32, total: u32, ts: i64) -> ChatMessage {
    ChatMessage {
        id: format!("msg-{group}-{index}"),
        sender: "user-1".to_string(),
        text: "[Hình ảnh]".to_string(),
        ts,
        media_group: Some(MediaGroupLayout {
            id: group.to_string(),
            index,
            total,
        }),
        ..Default::default()
    }
}

fn album(group: &str, count: u32, ts: i64) -> Vec<ChatMessage> {
    (0..count)
        .map(|i| album_photo(group, i, count, ts))
        .collect()
}

fn with_caption(mut msg: ChatMessage, caption: &str) -> ChatMessage {
    msg.link_desc = Some(caption.to_string());
    msg
}

fn runs(msgs: &[ChatMessage]) -> Vec<usize> {
    let refs: Vec<&ChatMessage> = msgs.iter().collect();
    album_run_lengths(&refs, |_| true, |m| m.link_desc.is_some())
}

#[test]
fn joins_zalo_albums_into_one_run_when_split_from_one_send() {
    let mut msgs = album("a", 3, 1_000);
    msgs.extend(album("b", 2, 5_000));
    assert_eq!(runs(&msgs), vec![5, 0, 0, 0, 0]);
}

#[test]
fn keeps_albums_separate_when_sent_more_than_a_minute_apart() {
    let mut msgs = album("a", 2, 1_000);
    msgs.extend(album("b", 2, 1_000 + ALBUM_SPLIT_GAP_MS + 1));
    assert_eq!(runs(&msgs), vec![2, 0, 2, 0]);
}

#[test]
fn keeps_albums_separate_when_both_carry_a_caption() {
    let mut msgs = album("a", 2, 1_000);
    msgs[0] = with_caption(msgs[0].clone(), "Sa Pa");
    let mut second = album("b", 2, 5_000);
    second[1] = with_caption(second[1].clone(), "Bản Cát Cát");
    msgs.extend(second);
    assert_eq!(runs(&msgs), vec![2, 0, 2, 0]);
}

#[test]
fn joins_albums_when_only_one_carries_a_caption() {
    let mut msgs = album("a", 2, 1_000);
    let mut second = album("b", 2, 5_000);
    second[0] = with_caption(second[0].clone(), "Bản Cát Cát");
    msgs.extend(second);
    assert_eq!(runs(&msgs), vec![4, 0, 0, 0]);
}

#[test]
fn covers_every_photo_with_rows_no_wider_than_the_columns_when_planning_rows() {
    for n in 1..=120 {
        let cols = album_columns(n);
        let plan = album_row_plan(n, cols);
        assert_eq!(plan.iter().sum::<usize>(), n, "n = {n}");
        assert!(plan.iter().all(|&c| (1..=cols).contains(&c)), "n = {n}");
        // Wider rows only ever sit above the full rows.
        assert!(plan.windows(2).all(|w| w[0] <= w[1]), "n = {n}: {plan:?}");
    }
}

#[test]
fn puts_wider_rows_on_top_when_photos_do_not_fill_the_last_row() {
    assert_eq!(album_row_plan(3, 3), vec![1, 2]);
    assert_eq!(album_row_plan(5, 3), vec![2, 3]);
    assert_eq!(album_row_plan(7, 3), vec![2, 2, 3]);
    assert_eq!(album_row_plan(9, 3), vec![3, 3, 3]);
    assert_eq!(album_row_plan(16, 4), vec![4, 4, 4, 4]);
    assert_eq!(album_row_plan(57, 4)[..3], [2, 3, 4]);
}

#[test]
fn fills_the_row_exactly_when_tile_widths_round_down() {
    for cols in 1..=4 {
        let widths = row_tile_widths(cols, 495.0);
        let total: f32 = widths.iter().sum::<f32>() + ALBUM_GAP * (cols as f32 - 1.0);
        assert!((total - 495.0).abs() < 0.01, "cols = {cols}");
    }
}

#[test]
fn takes_the_full_bubble_width_when_album_has_ten_or_more_photos() {
    assert_eq!(album_grid_width(9, 496.0), SMALL_ALBUM_MAX_W);
    assert_eq!(album_grid_width(10, 496.0), 496.0);
}

#[test]
fn collapses_to_four_rows_behind_a_counter_tile_when_album_is_long() {
    assert_eq!(visible_tiles(9, false), (9, 0));
    assert_eq!(visible_tiles(16, false), (16, 0));
    // 57 photos: sixteen tiles, the sixteenth hides itself plus the 41 after it.
    assert_eq!(visible_tiles(57, false), (16, 42));
}

#[test]
fn shows_every_photo_when_long_album_is_expanded() {
    assert_eq!(visible_tiles(57, true), (57, 0));
}

#[test]
fn keeps_albums_separate_when_later_album_quotes_a_message() {
    let mut msgs = album("a", 2, 1_000);
    let mut second = album("b", 2, 5_000);
    second[0].reply_to_id = Some("msg-original".to_string());
    msgs.extend(second);
    assert_eq!(runs(&msgs), vec![2, 0, 2, 0]);
}
