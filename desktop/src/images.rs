//! Images in notes: where an image's file is, the web images the preview downloads, and the
//! images you insert, paste or drop into a note. Inserted images go to `attachments/` in the
//! notes folder, and the note links them with a path relative to its own folder.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rune::{FileDialogOptions, Tx};

use crate::app::App;
use crate::md::{self, Img};

/// The folder inside the notes folder that takes inserted images.
pub const ATTACHMENTS: &str = "attachments";
/// Larger files neither insert nor sync.
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Where an image's pixels come from.
pub enum Source {
    File(PathBuf),
    Url(String),
    /// No file at the path the note gives.
    Missing(String),
}

/// A web image: on its way, here, or failed.
#[derive(Clone)]
pub enum Remote {
    Loading,
    Ready(rune::Image),
    Failed(String),
}

/// The image cache and the web images, made when the app gets its waker.
#[derive(Default)]
pub struct Images {
    pub cache: Option<Arc<rune::ImageCache>>,
    remote: Arc<Mutex<HashMap<String, Remote>>>,
    remote_any: std::sync::atomic::AtomicBool,
    waker: Option<rune::Waker>,
    /// The image files in the open notes folder, for `![[name]]` embeds. Made on first use.
    index: std::cell::RefCell<Option<Vec<String>>>,
    /// Handles of the files the preview shows, by path and file time. The cache frees an image
    /// when its last handle drops, so these keep a loading image alive between frames.
    files: std::cell::RefCell<HashMap<(PathBuf, u128), rune::Image>>,
    /// Async thumbnail handles for the Attachments Gallery Tab (320 pt max decode width), keyed
    /// by `(path, modified_ns)` so rendering tiles performs zero `fs::metadata` syscalls.
    thumbs: std::cell::RefCell<HashMap<(PathBuf, u128), rune::Image>>,
    /// How many kept images had loaded at the last poll.
    done: std::cell::Cell<usize>,
    /// Counts what changes the pictures the reader page shows: a load, or the folder's image
    /// files. Part of the page's memo version (`ui::preview`).
    pub epoch: std::cell::Cell<u64>,
}

impl Images {
    pub fn start(&mut self, waker: rune::Waker) {
        self.cache = Some(Arc::new(rune::ImageCache::new(waker.clone())));
        self.waker = Some(waker);
    }

    /// An image file, loaded once and kept while the preview shows it. A file that changed on
    /// disk loads again.
    pub fn file(&self, path: &Path) -> Option<rune::Image> {
        let cache = self.cache.as_ref()?;
        let t = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let mut files = self.files.borrow_mut();
        if files.len() > 96 {
            files.clear();
        }
        Some(files.entry((path.to_path_buf(), t)).or_insert_with(|| cache.file(path, 1200.0, crate::theme::scale())).clone())
    }

    /// An attachment thumbnail decoded asynchronously at gallery tile resolution (`320 pt` max),
    /// keyed by `(path, modified_ns)` so grid frames avoid per-tile filesystem metadata calls.
    pub fn thumb(&self, path: &Path, modified_ns: u128) -> Option<rune::Image> {
        let cache = self.cache.as_ref()?;
        let mut thumbs = self.thumbs.borrow_mut();
        if thumbs.len() > 256 {
            thumbs.clear();
        }
        Some(
            thumbs
                .entry((path.to_path_buf(), modified_ns))
                .or_insert_with(|| cache.file(path, 320.0, crate::theme::scale()))
                .clone(),
        )
    }

    /// True when an image loaded since the last call, so the view runs again with its size.
    pub fn poll(&self) -> bool {
        let local = self.files.borrow().values().filter(|i| i.is_ready()).count();
        let thumbs = self.thumbs.borrow().values().filter(|i| i.is_ready()).count();
        let remote = if self.remote_any.load(std::sync::atomic::Ordering::Relaxed) {
            self.remote.lock().unwrap_or_else(std::sync::PoisonError::into_inner).values().filter(|r| !matches!(r, Remote::Loading)).count()
        } else {
            0
        };
        let n = local + thumbs + remote;
        let changed = n != self.done.get();
        self.done.set(n);
        if changed {
            self.epoch.set(self.epoch.get() + 1);
        }
        changed
    }

    /// The folder's image files changed: the next embed lookup lists them again.
    pub fn forget_index(&self) {
        *self.index.borrow_mut() = None;
        self.epoch.set(self.epoch.get() + 1);
    }

    /// A web image, downloaded once on another thread. Later calls get it from memory.
    pub fn remote(&self, url: &str) -> Remote {
        let mut map = self.remote.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(r) = map.get(url) {
            return r.clone();
        }
        let Some(cache) = self.cache.clone() else { return Remote::Failed("No image cache.".into()) };
        if map.len() >= 128 {
            map.retain(|_, v| matches!(v, Remote::Loading));
        }
        self.remote_any.store(true, std::sync::atomic::Ordering::Relaxed);
        map.insert(url.to_string(), Remote::Loading);
        let (slot, waker, url2) = (self.remote.clone(), self.waker.clone(), url.to_string());
        let _ = std::thread::Builder::new().name("quire-image".into()).spawn(move || {
            let got = fetch(&url2).map(|bytes| cache.load(bytes));
            let r = match got {
                Ok(img) => Remote::Ready(img),
                Err(e) => Remote::Failed(e),
            };
            slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(url2, r);
            if let Some(w) = waker {
                w();
            }
        });
        Remote::Loading
    }
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(30)).build();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    resp.into_reader().take(MAX_BYTES).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Every image file under `root`, as paths relative to it. Hidden folders stay out.
pub fn list(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push((e.path(), child)),
                Ok(t) if t.is_file() && md::is_image(&name) => out.push(child),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// `name` with a number before the extension until no file in `dir` has it.
fn unique(dir: &Path, name: &str) -> String {
    let (stem, ext) = name.rsplit_once('.').map_or((name, ""), |(s, e)| (s, e));
    let mut n = 1;
    loop {
        let cand = match (n, ext.is_empty()) {
            (1, true) => stem.to_string(),
            (1, false) => format!("{stem}.{ext}"),
            (_, true) => format!("{stem} {n}"),
            (_, false) => format!("{stem} {n}.{ext}"),
        };
        if !dir.join(&cand).exists() {
            return cand;
        }
        n += 1;
    }
}

impl App {
    /// Where the pixels of an image in the active note come from.
    pub fn image_source(&self, img: &Img) -> Source {
        let src = img.src.trim();
        if src.starts_with("http://") || src.starts_with("https://") {
            return Source::Url(src.to_string());
        }
        let Some(v) = &self.vault else { return Source::Missing(src.to_string()) };
        let dir = self.active.as_deref().map_or("", md::dir);
        if img.embed {
            let mut idx = self.images.index.borrow_mut();
            let all = idx.get_or_insert_with(|| list(&v.path));
            let want = src.to_lowercase();
            let name = want.rsplit('/').next().unwrap_or(&want).to_string();
            // The exact path first, then the same name in the note's folder, then anywhere.
            let hit = all
                .iter()
                .find(|p| p.to_lowercase() == want)
                .or_else(|| all.iter().find(|p| md::dir(p) == dir && p.to_lowercase().ends_with(&name)))
                .or_else(|| all.iter().find(|p| p.rsplit('/').next().is_some_and(|n| n.to_lowercase() == name)));
            return hit.map_or_else(|| Source::Missing(src.to_string()), |p| Source::File(v.path.join(p)));
        }
        if let Some(p) = src.strip_prefix("file://") {
            return Source::File(PathBuf::from(p));
        }
        if Path::new(src).is_absolute() {
            return Source::File(PathBuf::from(src));
        }
        // Relative to the note, as Markdown means it, then relative to the notes folder.
        for base in [dir, ""] {
            if let Some(rel) = md::resolve(base, src) {
                let p = v.path.join(&rel);
                if p.is_file() {
                    return Source::File(p);
                }
            }
        }
        Source::Missing(src.to_string())
    }

    /// Links image files at the caret of the active note. Files from outside the notes folder
    /// are copied into `attachments/` first. False when none of the files is an image.
    pub fn insert_images(&mut self, paths: &[PathBuf], tx: &mut Tx) -> bool {
        let Some(root) = self.vault.as_ref().map(|v| v.path.clone()) else { return false };
        if !self.has_active_note() {
            self.notice = Some("Open a note first, then add the image to it.".into());
            return false;
        }
        if self.active.as_deref().is_some_and(|a| self.note_locked(a)) {
            self.notice = Some("Unlock the note first, then add the image to it.".into());
            return false;
        }
        let images: Vec<&PathBuf> = paths.iter().filter(|p| md::is_image(&p.to_string_lossy())).collect();
        if images.is_empty() {
            if !paths.is_empty() {
                self.notice = Some("Only images can go into a note: PNG, JPEG, GIF, WebP, BMP, SVG or AVIF.".into());
            }
            return false;
        }
        // Nothing is copied for a place on the map that takes no image (unless editing in a sheet).
        if !self.sheet_editing() && self.mode == crate::app::Mode::Map && self.map_image_place(tx).is_none() {
            return false;
        }
        let mut rels = Vec::new();
        for p in images {
            let inside = p.canonicalize().ok().zip(root.canonicalize().ok()).and_then(|(p, r)| p.strip_prefix(&r).ok().map(Path::to_path_buf));
            let rel = match inside {
                Some(r) if !r.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) => r.to_string_lossy().replace('\\', "/"),
                _ => {
                    if std::fs::metadata(p).map_or(0, |m| m.len()) > MAX_BYTES {
                        self.notice = Some(format!("{} is larger than 50 MB, so Quire did not add it.", p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())));
                        continue;
                    }
                    let dir = root.join(ATTACHMENTS);
                    let name = p.file_name().map_or_else(|| "image.png".to_string(), |n| n.to_string_lossy().into_owned());
                    let name = unique(&dir, &name);
                    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(p, dir.join(&name))) {
                        self.notice = Some(format!("Could not copy {name}: {e}"));
                        continue;
                    }
                    self.ensure_attachments_folder_listed();
                    format!("{ATTACHMENTS}/{name}")
                }
            };
            rels.push(rel);
        }
        self.link_images(&rels, tx)
    }

    /// Saves pasted PNG bytes into `attachments/` and links them at the caret.
    pub fn paste_image(&mut self, png: &[u8], tx: &mut Tx) -> bool {
        let Some(root) = self.vault.as_ref().map(|v| v.path.clone()) else { return false };
        if !self.has_active_note() {
            return false;
        }
        if self.active.as_deref().is_some_and(|a| self.note_locked(a)) {
            self.notice = Some("Unlock the note first, then add the image to it.".into());
            return false;
        }
        if !self.sheet_editing() && self.mode == crate::app::Mode::Map && self.map_image_place(tx).is_none() {
            return false;
        }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let t = rune::LocalTime::at(ms);
        let name = format!("Pasted image {:04}-{:02}-{:02} {:02}.{:02}.{:02}.png", t.year, t.month, t.day, t.hour, t.minute, t.second);
        let dir = root.join(ATTACHMENTS);
        let name = unique(&dir, &name);
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| crate::vault::write_atomic(&dir.join(&name), png)) {
            self.notice = Some(format!("Could not save the pasted image: {e}"));
            return false;
        }
        self.ensure_attachments_folder_listed();
        self.link_images(&[format!("{ATTACHMENTS}/{name}")], tx)
    }

    /// A paste into the editor: image files and a copied image become links; pasting a URL over a
    /// non-empty single-line selection wraps it as `[selection](url)`. Other pastes go to the field.
    pub fn paste_content(&mut self, content: &rune::ClipboardContent, tx: &mut Tx) -> bool {
        if content.files().iter().any(|f| md::is_image(&f.to_string_lossy())) {
            return self.insert_images(content.files(), tx);
        }
        match content.image() {
            Some(img) if content.text().trim().is_empty() => return self.paste_image(img.png(), tx),
            _ => {}
        }
        if self.writing() {
            let pasted = content.text();
            let wrapped = {
                let e = self.target_edit();
                smart_url_paste(&e.text, e.anchor, e.focus, pasted).map(|(w, end)| (e.anchor.min(e.focus), e.anchor.max(e.focus), w, end))
            };
            if let Some((lo, hi, w, end)) = wrapped {
                let e = self.target_edit();
                e.undo_group(|e| {
                    e.set_selection(lo, hi);
                    e.insert(&w);
                    e.set_selection(end, end);
                });
                self.target_changed(tx);
                return true;
            }
        }
        false
    }

    /// Asks for an image file, then links it in the active note.
    pub fn pick_image(&mut self, tx: &mut Tx) {
        if !self.has_active_note() {
            return;
        }
        let options = FileDialogOptions { title: "Insert an image".into(), directory: Some(crate::store::documents_dir()), ..Default::default() }.filter("Images", &md::IMAGE_EXT);
        tx.open_file(options, |s: &mut App, result, tx| match result {
            Ok(Some(path)) => {
                s.insert_images(&[path], tx);
            }
            Ok(None) => {}
            Err(e) => s.notice = Some(format!("Could not show the file picker: {e}")),
        });
    }

    /// Writes `![name](path)` lines at the caret of the active editor (edit sheet or Source),
    /// into the selected card/column on the Board, or as a new node on the Map (MAP-048).
    fn link_images(&mut self, rels: &[String], tx: &mut Tx) -> bool {
        if rels.is_empty() {
            return false;
        }
        let dir = self.active.as_deref().map_or("", md::dir).to_string();
        let lines: Vec<String> = rels
            .iter()
            .map(|r| {
                let file = r.rsplit('/').next().unwrap_or(r);
                let alt = file.rsplit_once('.').map_or(file, |(b, _)| b);
                format!("![{}]({})", alt.replace(['[', ']'], ""), md::link_path(&md::relative(&dir, r)))
            })
            .collect();
        if self.sheet_editing() {
            let card_mode = self.sheet().and_then(|sh| sh.card).is_some_and(|cv| {
                if cv.new_in_column.is_some() {
                    return true;
                }
                let t = self.map_tree();
                t.find(cv.node).is_some_and(|i| crate::board::is_task(&t, i))
            });
            let e = self.target_edit();
            let s = format_image_paste(&e.text, e.anchor, e.focus, &lines, card_mode, true);
            e.paste(&s);
            self.images.forget_index();
            self.target_changed(tx);
            return true;
        }
        if self.mode == crate::app::Mode::Map {
            self.images.forget_index();
            return self.map_insert_images(&lines, tx);
        }
        if self.mode == crate::app::Mode::Board {
            self.images.forget_index();
            return self.board_insert_images(&lines, tx);
        }
        let in_source = self.mode == crate::app::Mode::Source;
        let e = self.cur_edit();
        if !in_source && let Some(fm) = crate::front_matter::split(&e.text) {
            let body_start = crate::sheet::line_bytes(&e.text, &(fm.end..fm.end)).start;
            if e.anchor.min(e.focus) < body_start {
                e.set_selection(body_start, body_start);
            }
        }
        let s = format_image_paste(&e.text, e.anchor, e.focus, &lines, false, false);
        e.paste(&s);
        self.after_edit();
        self.images.forget_index();
        if in_source {
            self.focus_editor(tx);
        }
        true
    }
}

/// Formats `lines` (`![alt](path)`) for pasting at `(anchor, focus)` inside `text`, preserving
/// indentation and keeping images inside a Kanban task card's body when `card_mode` is true.
pub(crate) fn format_image_paste(text: &str, anchor: usize, focus: usize, lines: &[String], card_mode: bool, in_sheet: bool) -> String {
    let lo = anchor.min(focus).min(text.len());
    let hi = anchor.max(focus).min(text.len());
    let before = text[..lo].chars().last();
    let after = text[hi..].chars().next();
    let line_start = text[..lo].rfind('\n').map_or(0, |i| i + 1);
    let line_prefix = &text[line_start..lo];
    let line_indent = &line_prefix[..line_prefix.len() - line_prefix.trim_start_matches([' ', '\t']).len()];
    let on_ws_only_prefix = !line_prefix.is_empty() && line_prefix.len() == line_indent.len();

    let card_body_indent = card_mode.then(|| {
        let first_line = text.split('\n').next().unwrap_or("");
        let item_indent = &first_line[..first_line.len() - first_line.trim_start_matches([' ', '\t']).len()];
        format!("{item_indent}  ")
    });

    let mut s = String::new();
    if let Some(ref min_indent) = card_body_indent {
        if line_start == 0 && !line_prefix.trim().is_empty() {
            s.push_str("\n\n");
            s.push_str(min_indent);
            s.push_str(&lines.join(&format!("\n{min_indent}")));
            if after.is_some_and(|c| c != '\n') {
                s.push('\n');
            }
            return s;
        }
        if line_prefix.is_empty() {
            s.push_str(min_indent);
            s.push_str(&lines.join(&format!("\n{min_indent}")));
            if after.is_some_and(|c| c != '\n') {
                s.push('\n');
            }
            return s;
        }
        if on_ws_only_prefix {
            let eff = if line_indent.len() >= min_indent.len() { line_indent } else { min_indent.as_str() };
            if line_indent.len() < min_indent.len() {
                s.push_str(&min_indent[line_indent.len()..]);
            }
            s.push_str(&lines.join(&format!("\n{eff}")));
            if after.is_some_and(|c| c != '\n') {
                s.push('\n');
            }
            return s;
        }
        let eff = if line_indent.len() >= min_indent.len() { line_indent } else { min_indent.as_str() };
        if before.is_some_and(|c| c != '\n') {
            s.push('\n');
        }
        s.push_str(eff);
        s.push_str(&lines.join(&format!("\n{eff}")));
        if after.is_some_and(|c| c != '\n') {
            s.push('\n');
        }
        return s;
    }

    if on_ws_only_prefix {
        s.push_str(&lines.join(&format!("\n{line_indent}")));
    } else {
        if before.is_some_and(|c| c != '\n') {
            s.push('\n');
        }
        if !line_indent.is_empty() {
            s.push_str(line_indent);
            s.push_str(&lines.join(&format!("\n{line_indent}")));
        } else {
            s.push_str(&lines.join("\n"));
        }
    }
    if in_sheet {
        if after.is_some_and(|c| c != '\n') {
            s.push('\n');
        }
    } else if after.is_none_or(|c| c != '\n') {
        s.push('\n');
    }
    s
}

/// True when `s` is a single-token `http://` or `https://` URL.
pub fn is_http_url(s: &str) -> bool {
    let t = s.trim();
    (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace) && t.len() > 8
}

/// When pasting an `http://` / `https://` URL over a non-empty single-line text selection, wraps
/// the selection as `[selected](url)` instead of overwriting the label.
pub fn smart_url_paste(text: &str, a: usize, b: usize, pasted: &str) -> Option<(String, usize)> {
    let url = pasted.trim();
    if !is_http_url(url) {
        return None;
    }
    let (lo, hi) = (a.min(b).min(text.len()), a.max(b).min(text.len()));
    if lo >= hi || !text.is_char_boundary(lo) || !text.is_char_boundary(hi) {
        return None;
    }
    let sel = &text[lo..hi];
    if sel.contains('\n') || sel.trim().is_empty() || is_http_url(sel) {
        return None;
    }
    let wrapped = format!("[{sel}]({url})");
    let end = lo + wrapped.len();
    Some((wrapped, end))
}

#[cfg(test)]
mod tests {
    use super::{format_image_paste, smart_url_paste};

    #[test]
    fn smart_url_paste_wraps_single_line_selection() {
        let text = "Read Quire docs here.";
        let lo = text.find("Quire docs").unwrap();
        let hi = lo + "Quire docs".len();
        let (wrapped, end) = smart_url_paste(text, lo, hi, "https://quire.app/docs").unwrap();
        assert_eq!(wrapped, "[Quire docs](https://quire.app/docs)");
        assert_eq!(end, lo + wrapped.len());
        assert!(smart_url_paste(text, lo, lo, "https://quire.app").is_none(), "empty selection does not wrap");
        assert!(smart_url_paste(text, lo, hi, "plain text").is_none(), "non-URL paste does not wrap");
        assert!(smart_url_paste("line1\nline2", 0, 11, "https://quire.app").is_none(), "multi-line selection does not wrap");
        assert!(smart_url_paste("https://a.com", 0, 13, "https://b.com").is_none(), "URL selection replaces normally");
    }

    #[test]
    fn format_image_paste_preserves_indent_and_card_body() {
        let img = vec!["![shot](attachments/shot.png)".to_string()];

        // Source mode plain prose at end of line.
        assert_eq!(format_image_paste("Hello", 5, 5, &img, false, false), "\n![shot](attachments/shot.png)\n");

        // Source mode on an already-indented blank line keeps the indent without stripping it.
        assert_eq!(format_image_paste("- [ ] Task\n  ", 13, 13, &img, false, false), "![shot](attachments/shot.png)\n");

        // Kanban card mini-editor on the title line puts image as an indented body block.
        let card = "- [ ] Fix paste";
        assert_eq!(
            format_image_paste(card, card.len(), card.len(), &img, true, true),
            "\n\n  ![shot](attachments/shot.png)"
        );

        // Kanban card mini-editor after Enter+Enter (col 0 blank line) still indents into the card.
        let card_blank = "- [ ] Fix paste\n\n";
        assert_eq!(
            format_image_paste(card_blank, card_blank.len(), card_blank.len(), &img, true, true),
            "  ![shot](attachments/shot.png)"
        );

        // Kanban card mini-editor at end of an indented body line keeps body indent.
        let card_body = "- [ ] Fix paste\n\n  Details";
        assert_eq!(
            format_image_paste(card_body, card_body.len(), card_body.len(), &img, true, true),
            "\n  ![shot](attachments/shot.png)"
        );
    }
}
