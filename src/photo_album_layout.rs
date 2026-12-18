//! Pure layout and grouping rules for photo albums in the chat view: which consecutive photo
//! messages form one album, and how an album's tiles are arranged in rows. Kept free of GUI
//! types so the rules are testable on their own.

use crate::chat::ChatMessage;

/// Gap between tiles, in points.
pub const ALBUM_GAP: f32 = 3.0;
/// Widest a small album grows, in points; large albums take the whole bubble width.
pub const SMALL_ALBUM_MAX_W: f32 = 360.0;
/// Albums with at least this many photos use the large layout: full width, more columns.
pub const LARGE_ALBUM_MIN_PHOTOS: usize = 10;
/// Columns of a large album.
pub const LARGE_ALBUM_COLS: usize = 4;
/// Columns of a small album.
pub const SMALL_ALBUM_COLS: usize = 3;
/// Rows a large album shows while collapsed; the last tile carries the "+N" counter.
pub const COLLAPSED_ROWS: usize = 4;
/// Longest gap between two Zalo albums from the same sender that still shows them as one.
/// Zalo splits a large send into albums of at most 50 photos, each with its own group id.
pub const ALBUM_SPLIT_GAP_MS: i64 = 60_000;
/// Longest gap between two ungrouped photos from the same sender that still form an album.
const UNGROUPED_BURST_GAP_MS: i64 = 15_000;
/// Most ungrouped photos joined into one album.
const UNGROUPED_BURST_MAX: usize = 9;

fn is_large_album(count: usize) -> bool {
    count >= LARGE_ALBUM_MIN_PHOTOS
}

/// Columns of the regular rows for an album of `count` photos.
pub fn album_columns(count: usize) -> usize {
    if is_large_album(count) {
        LARGE_ALBUM_COLS
    } else {
        SMALL_ALBUM_COLS
    }
}

/// Width of an album of `count` photos: large albums fill the bubble's text area so more of
/// them fits on screen, small ones stay at most [`SMALL_ALBUM_MAX_W`].
pub fn album_grid_width(count: usize, max_text_width: f32) -> f32 {
    if is_large_album(count) {
        max_text_width.floor()
    } else {
        max_text_width.min(SMALL_ALBUM_MAX_W).floor()
    }
}

/// Tiles per row for `n` photos laid out in rows of `cols`. The remainder goes into wider rows
/// at the top so the album opens on its largest photos instead of ending on an orphan tile.
pub fn album_row_plan(n: usize, cols: usize) -> Vec<usize> {
    let cols = cols.max(2);
    let mut rows = match n {
        0 => return Vec::new(),
        1 => return vec![1],
        2 => return vec![2],
        3 => return vec![1, 2],
        4 => return vec![2, 2],
        _ => match (cols, n % cols) {
            (_, 0) => Vec::new(),
            (3, 1) => vec![2, 2],
            (_, 1) => vec![2, cols - 1],
            (_, r) => vec![r],
        },
    };
    let used: usize = rows.iter().sum();
    rows.extend(std::iter::repeat_n(cols, (n - used) / cols));
    rows
}

/// Tile widths for one row of `cols` tiles across `row_w`; the last tile absorbs the rounding
/// remainder so every row ends on the same edge.
pub fn row_tile_widths(cols: usize, row_w: f32) -> Vec<f32> {
    if cols == 0 {
        return Vec::new();
    }
    let gaps = ALBUM_GAP * (cols as f32 - 1.0);
    let tile = ((row_w - gaps) / cols as f32).floor();
    let mut widths = vec![tile; cols];
    widths[cols - 1] = row_w - gaps - tile * (cols as f32 - 1.0);
    widths
}

/// Row height for `cols` tiles across `row_w`: a single photo is a wide banner, pairs are
/// slightly landscape, rows of three or more are square.
pub fn row_height(cols: usize, row_w: f32) -> f32 {
    let tile = (row_w - ALBUM_GAP * (cols as f32 - 1.0)) / cols.max(1) as f32;
    match cols {
        1 => (row_w * 0.62).round(),
        2 => (tile * 0.8).round(),
        _ => tile.floor(),
    }
}

/// Tiles a collapsed album shows, or `None` when the album never collapses.
pub fn collapse_limit(total: usize) -> Option<usize> {
    let limit = LARGE_ALBUM_COLS * COLLAPSED_ROWS;
    (is_large_album(total) && total > limit).then_some(limit)
}

/// Number of tiles to draw and how many photos the last of them hides.
pub fn visible_tiles(total: usize, expanded: bool) -> (usize, usize) {
    match collapse_limit(total) {
        Some(limit) if !expanded => (limit, total - limit + 1),
        _ => (total, 0),
    }
}

/// For each message in display order: the album run length when it starts a run of two or
/// more consecutive photos from the same side and sender, `0` when it belongs to a run started
/// earlier (not drawn on its own), and `1` otherwise.
///
/// Photos sharing a `media_group` id form one run. Back-to-back Zalo albums from the same
/// sender less than [`ALBUM_SPLIT_GAP_MS`] apart join it too, since Zalo splits large sends,
/// unless both carry a caption: one album shows one caption, so joining them would hide one.
/// A later album that quotes a message keeps its own row, since only the row's first message
/// shows its quote.
/// Ungrouped photos join when sent in a short burst. `is_photo` says whether a message renders
/// as a photo; `has_caption` whether it carries a user caption.
pub fn album_run_lengths(
    msgs: &[&ChatMessage],
    is_photo: impl Fn(&ChatMessage) -> bool,
    has_caption: impl Fn(&ChatMessage) -> bool,
) -> Vec<usize> {
    let album_key = |m: &ChatMessage| -> Option<(String, bool, String)> {
        let group = m.media_group.as_ref()?;
        let sender_key = if m.is_outgoing {
            String::new()
        } else {
            m.sender.clone()
        };
        is_photo(m).then(|| (group.id.clone(), m.is_outgoing, sender_key))
    };
    // Whether the Zalo album starting at `start` has a captioned photo.
    let group_has_caption = |start: usize, group_id: &str| -> bool {
        msgs[start..]
            .iter()
            .take_while(|m| m.media_group.as_ref().is_some_and(|g| g.id == group_id))
            .any(|m| has_caption(m))
    };
    // Whether the Zalo album starting at `start` replies to a message.
    let group_has_quote = |start: usize, group_id: &str| -> bool {
        msgs[start..]
            .iter()
            .take_while(|m| m.media_group.as_ref().is_some_and(|g| g.id == group_id))
            .any(|m| m.reply_to_id.as_deref().is_some_and(|id| !id.is_empty()))
    };
    let mut out = vec![1usize; msgs.len()];
    let mark_run = |out: &mut Vec<usize>, start: usize, end: usize| {
        if end - start >= 2 {
            out[start] = end - start;
            for slot in &mut out[start + 1..end] {
                *slot = 0;
            }
        }
    };
    let mut i = 0;
    while i < msgs.len() {
        if let Some(mut key) = album_key(msgs[i]) {
            let mut run_has_caption = group_has_caption(i, &key.0);
            let mut end = i + 1;
            while end < msgs.len() {
                let Some(next) = album_key(msgs[end]) else {
                    break;
                };
                if next != key {
                    let (prev, cur) = (msgs[end - 1], msgs[end]);
                    let continues_split_send = next.1 == key.1
                        && next.2 == key.2
                        && prev.ts > 0
                        && cur.ts > 0
                        && (cur.ts - prev.ts).abs() <= ALBUM_SPLIT_GAP_MS;
                    let next_has_caption = group_has_caption(end, &next.0);
                    if !continues_split_send
                        || (run_has_caption && next_has_caption)
                        || group_has_quote(end, &next.0)
                    {
                        break;
                    }
                    run_has_caption |= next_has_caption;
                }
                key = next;
                end += 1;
            }
            mark_run(&mut out, i, end);
            i = end;
            continue;
        }
        let first = msgs[i];
        if is_photo(first) && first.media_group.is_none() && first.ts > 0 {
            let mut end = i + 1;
            while end < msgs.len()
                && end - i < UNGROUPED_BURST_MAX
                && is_photo(msgs[end])
                && msgs[end].media_group.is_none()
                && msgs[end].ts > 0
                && msgs[end].is_outgoing == first.is_outgoing
                && (msgs[end].is_outgoing || msgs[end].sender == first.sender)
                && (msgs[end].ts - msgs[end - 1].ts).abs() <= UNGROUPED_BURST_GAP_MS
            {
                end += 1;
            }
            mark_run(&mut out, i, end);
            i = end;
            continue;
        }
        i += 1;
    }
    out
}
