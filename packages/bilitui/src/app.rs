use crate::{
    api::Api,
    media::{self, Download, Progress},
    model::{self, Video},
    store::{self, Config},
};
use anyhow::{bail, Context, Result};
use base64::Engine;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind,
};
use futures_util::StreamExt;
use mayon_ui::{
    self as ui,
    input::TextInput,
    search::{Matcher, SearchCache},
    shell::Shell,
    text,
    theme::*,
    widgets::{self, DataTable},
    ListState, Tone,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    io::{self, Cursor as IoCursor, Write},
    time::Duration,
};
use tokio::sync::mpsc;

/// Page tabs: the shell numbers them on wide terminals and drops the numbers on
/// compact ones. Labels keep the historical page order (1–9 shortcuts).
const TABS: [ui::Tab<'static>; 9] = [
    ui::Tab::numbered(1, "推荐"),
    ui::Tab::numbered(2, "热门"),
    ui::Tab::numbered(3, "排行"),
    ui::Tab::numbered(4, "动态"),
    ui::Tab::numbered(5, "搜索"),
    ui::Tab::numbered(6, "收藏"),
    ui::Tab::numbered(7, "稍后"),
    ui::Tab::numbered(8, "历史"),
    ui::Tab::numbered(9, "下载"),
];
const HELP:&str="1–9 切页 · j/k / ↑↓ / 滚轮 移动 · Enter 详情 / 打开 UP / 收藏夹\np 播放 · [ / ] 分 P · Q 清晰度（0 最高可用） · r 相关推荐\nu UP 投稿 · g 合集 · n / N 下一页 / 上一页 · R 刷新\ns 搜索 · Tab 切换视频/UP · / 本地过滤 · Esc 返回/清除过滤\nl 点赞 · c 投币（确认后投 1 枚） · f 选择收藏夹 · w 稍后再看\nv 下载视频 · a 下载音频 · A 下载当前视频全部分 P · G 下载合集\ny 复制链接（OSC52） · d 下次播放弹幕开关 · h 历史回报开关\nL 扫码登录（Esc 取消） · ? 帮助 · q 退出\n搜索输入：↑↓ 选历史/建议 · Tab 获取建议（单次请求）\n下载串行执行；退出会取消未完成任务，不覆盖已有文件。";
#[derive(Clone)]
struct Folder {
    id: u64,
    title: String,
    count: u64,
}
enum Message {
    Page(Vec<Video>, String),
    CursorPage {
        page: usize,
        pn: u64,
        list: Vec<Video>,
        title: String,
        next: Option<Cursor>,
    },
    Read(u64, Box<Message>),
    Detail(Box<Video>, Vec<Video>),
    Folders(Vec<Folder>, bool, Option<Video>),
    Cover(String, Vec<u8>),
    Qr(String, String),
    Login(String),
    Suggestions(Vec<String>),
    Notice(String),
    Error(String),
}
#[derive(Clone, Debug, Default)]
struct Cursor {
    offset: Option<String>,
    max: Option<String>,
    view_at: Option<String>,
    business: Option<String>,
}
enum Modal {
    Help,
    Error(String),
    Input {
        kind: InputKind,
        value: TextInput,
        choices: Vec<String>,
        selected: Option<usize>,
    },
    Confirm(Video),
    Favourite(Vec<Folder>, usize, Video),
    Qr {
        key: String,
        art: String,
        status: String,
        last: std::time::Instant,
    },
    Quality(Vec<(u64, String)>, usize),
}
#[derive(Clone, Copy)]
enum InputKind {
    Search,
    Filter,
}
struct QueueItem {
    title: String,
    state: String,
    bytes: u64,
}
/// Decoded cover plus its Kitty base64 payload. Painting happens on every
/// dirty frame, so the encoding is cached here instead of per paint.
struct CoverImage {
    url: String,
    encoded: String,
}
impl CoverImage {
    fn new(url: String, png: Vec<u8>) -> Self {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
        Self { url, encoded }
    }
}
/// Memoized result of the current filter over one row snapshot. `filtered()`
/// is called several times per frame (hint, selection, detail, rows) and every
/// call used to reformat every row and re-run the matcher, so a cached snapshot
/// keyed by filter text and row version avoids that repeated work.
#[derive(Default)]
struct FilterCache {
    filter: String,
    version: u64,
    indices: Vec<usize>,
}

/// Identity and geometry of the Kitty placement currently on screen. The
/// base64 payload of a cover is hundreds of kilobytes, so it is uploaded again
/// only when the image or its rectangle actually changed instead of after every
/// dirty frame.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PaintedCover {
    url: String,
    rect: Rect,
}
pub struct App {
    api: Api,
    config: Config,
    demo: bool,
    page: usize,
    pn: u64,
    list: Vec<Video>,
    selected: usize,
    detail: Option<Video>,
    related: Vec<Video>,
    part: usize,
    quality: u64,
    filter: TextInput,
    filter_before: TextInput,
    filtering: bool,
    search: SearchCache,
    /// Bumped whenever `list`/`queue` content changes so match caches expire.
    list_version: u64,
    queue_version: u64,
    list_filter: RefCell<FilterCache>,
    queue_filter: RefCell<FilterCache>,
    loaded_page: (usize, u64),
    query: String,
    up_search: bool,
    heading: String,
    notice: String,
    notice_display: ui::Notice,
    last_notice: String,
    loading: bool,
    error: Option<String>,
    modal: Option<Modal>,
    tx: mpsc::UnboundedSender<Message>,
    rx: mpsc::UnboundedReceiver<Message>,
    jobs: Vec<tokio::task::JoinHandle<()>>,
    read_job: Option<tokio::task::JoinHandle<()>>,
    cover_job: Option<tokio::task::JoinHandle<()>>,
    focused: bool,
    resume_read: bool,
    download: mpsc::UnboundedSender<Download>,
    progress: mpsc::UnboundedReceiver<Progress>,
    queue: Vec<QueueItem>,
    play_notice: mpsc::UnboundedReceiver<String>,
    play_tx: mpsc::UnboundedSender<String>,
    player: Option<tokio::task::JoinHandle<()>>,
    image: Option<CoverImage>,
    image_requested: String,
    image_rect: Option<Rect>,
    painted_cover: Option<PaintedCover>,
    list_rect: Rect,
    /// Data-row region of the last drawn list card, used for mouse hit testing.
    list_body: Rect,
    /// Absolute index of the first visible data row (from the table geometry).
    list_offset: usize,
    /// Clickable tab rectangles reported by the shell header of this frame.
    tab_areas: Vec<Rect>,
    context_mid: Option<u64>,
    context_folder: Option<u64>,
    kitty: bool,
    polling: bool,
    cursors: HashMap<(usize, u64), Cursor>,
    read_generation: u64,
}
impl Drop for App {
    fn drop(&mut self) {
        for job in &self.jobs {
            job.abort();
        }
        if let Some(job) = &self.read_job {
            job.abort();
        }
        if let Some(job) = &self.player {
            job.abort();
        }
        if let Some(job) = &self.cover_job {
            job.abort();
        }
    }
}
impl App {
    pub fn new(api: Api, config: Config, demo: bool, cover: Option<Vec<u8>>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let (download, job_rx) = mpsc::unbounded_channel();
        let (updates, progress) = mpsc::unbounded_channel();
        let (play_tx, play_notice) = mpsc::unbounded_channel();
        let jobs = if demo {
            vec![]
        } else {
            vec![tokio::spawn(media::download_worker(
                api.clone(),
                job_rx,
                updates,
            ))]
        };
        let list = if demo { demo_videos() } else { Vec::new() };
        let image = cover
            .and_then(|b| encode_image(&b).ok())
            .map(|b| CoverImage::new("demo".into(), b));
        Self {
            api,
            config,
            demo,
            page: 0,
            pn: 1,
            list,
            selected: 0,
            detail: None,
            related: vec![],
            part: 0,
            quality: 0,
            filter: TextInput::default(),
            filter_before: TextInput::default(),
            filtering: false,
            search: SearchCache::default(),
            list_version: 1,
            queue_version: 1,
            list_filter: RefCell::new(FilterCache::default()),
            queue_filter: RefCell::new(FilterCache::default()),
            loaded_page: (0, 1),
            query: String::new(),
            up_search: false,
            heading: "首页推荐".into(),
            notice: if demo {
                "离线样例 · 不访问网络、不读取登录状态".into()
            } else {
                "正在加载…".into()
            },
            notice_display: ui::Notice::default(),
            last_notice: String::new(),
            loading: false,
            error: None,
            modal: None,
            tx,
            rx,
            jobs,
            read_job: None,
            cover_job: None,
            focused: true,
            resume_read: false,
            download,
            progress,
            queue: vec![],
            play_notice,
            play_tx,
            player: None,
            image,
            image_requested: String::new(),
            image_rect: None,
            painted_cover: None,
            list_rect: Rect::default(),
            list_body: Rect::default(),
            list_offset: 0,
            tab_areas: Vec::new(),
            context_mid: None,
            context_folder: None,
            kitty: std::env::var("TERM").is_ok_and(|s| s.contains("kitty"))
                || std::env::var_os("KITTY_WINDOW_ID").is_some(),
            polling: false,
            cursors: HashMap::new(),
            read_generation: 0,
        }
    }
    pub fn fixture(&mut self, value: Value) {
        self.set_list(model::videos(&value["list"]));
        self.heading = "热门 · 匿名公开录制".into();
        if let Some(image) = &mut self.image {
            image.url = self
                .list
                .first()
                .map(|v| v.cover.clone())
                .unwrap_or_default();
        }
    }
    fn request(
        &mut self,
        future: impl std::future::Future<Output = Result<Message>> + Send + 'static,
    ) {
        self.cancel_read();
        let generation = self.read_generation;
        let tx = self.tx.clone();
        self.notice = "加载中…".into();
        self.loading = true;
        self.error = None;
        self.read_job = Some(tokio::spawn(async move {
            let result = match future.await {
                Ok(v) => v,
                Err(e) => Message::Error(e.to_string()),
            };
            let _ = tx.send(Message::Read(generation, Box::new(result)));
        }));
    }
    fn cancel_read(&mut self) {
        self.read_generation = self.read_generation.wrapping_add(1);
        if let Some(job) = self.read_job.take() {
            job.abort();
        }
    }
    fn independent(
        &mut self,
        future: impl std::future::Future<Output = Result<Message>> + Send + 'static,
    ) {
        let tx = self.tx.clone();
        self.jobs.retain(|j| !j.is_finished());
        self.jobs.push(tokio::spawn(async move {
            let result = match future.await {
                Ok(v) => v,
                Err(e) => Message::Error(e.to_string()),
            };
            let _ = tx.send(result);
        }));
    }
    fn current(&self) -> Option<Video> {
        let indices = self.filtered_indices();
        let video = self.list.get(*indices.get(self.selected)?)?;
        if let Some(detail) = &self.detail {
            if detail.bvid == video.bvid {
                return Some(detail.clone());
            }
        }
        Some(video.clone())
    }
    /// Replaces the row snapshot and drops stale filter matches.
    fn set_list(&mut self, list: Vec<Video>) {
        self.list = list;
        self.list_version = self.list_version.wrapping_add(1);
    }
    fn clear_list(&mut self) {
        self.list.clear();
        self.list_version = self.list_version.wrapping_add(1);
    }
    fn push_queue_item(&mut self, item: QueueItem) {
        self.queue.push(item);
        self.queue_version = self.queue_version.wrapping_add(1);
    }
    fn set_queue_progress(&mut self, id: usize, state: String, bytes: u64) {
        if let Some(item) = self.queue.get_mut(id) {
            item.state = state;
            if bytes > 0 {
                item.bytes = bytes;
            }
        }
        // The state text participates in filtering, so refresh cached matches.
        self.queue_version = self.queue_version.wrapping_add(1);
    }
    fn refresh_list_filter(&self) {
        if self.filter.is_empty() {
            return;
        }
        let mut cache = self.list_filter.borrow_mut();
        if cache.version == self.list_version && cache.filter == self.filter.as_str() {
            return;
        }
        let matcher = Matcher::new(&self.filter);
        let mut scored: Vec<(u32, usize)> = self
            .list
            .iter()
            .enumerate()
            .filter_map(|(index, video)| {
                self.search
                    .find(
                        &matcher,
                        &format!("{} {} {}", video.title, video.up, video.bvid),
                    )
                    .map(|hit| (hit.score, index))
            })
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        cache.indices.clear();
        cache
            .indices
            .extend(scored.into_iter().map(|(_, index)| index));
        cache.filter.clear();
        cache.filter.push_str(self.filter.as_str());
        cache.version = self.list_version;
    }
    fn refresh_queue_filter(&self) {
        if self.filter.is_empty() {
            return;
        }
        let mut cache = self.queue_filter.borrow_mut();
        if cache.version == self.queue_version && cache.filter == self.filter.as_str() {
            return;
        }
        let matcher = Matcher::new(&self.filter);
        cache.indices.clear();
        for (index, item) in self.queue.iter().enumerate() {
            if self
                .search
                .matches(&matcher, &format!("{} {}", item.title, item.state))
            {
                cache.indices.push(index);
            }
        }
        cache.filter.clear();
        cache.filter.push_str(self.filter.as_str());
        cache.version = self.queue_version;
    }
    fn filtered_indices(&self) -> Vec<usize> {
        if self.filter.is_empty() {
            return (0..self.list.len()).collect();
        }
        self.refresh_list_filter();
        self.list_filter.borrow().indices.clone()
    }
    fn filtered_len(&self) -> usize {
        if self.filter.is_empty() {
            return self.list.len();
        }
        self.refresh_list_filter();
        self.list_filter.borrow().indices.len()
    }
    #[cfg(test)]
    fn filtered(&self) -> Vec<&Video> {
        self.filtered_indices()
            .into_iter()
            .filter_map(|index| self.list.get(index))
            .collect()
    }
    fn filtered_queue(&self) -> Vec<usize> {
        if self.filter.is_empty() {
            return (0..self.queue.len()).collect();
        }
        self.refresh_queue_filter();
        self.queue_filter.borrow().indices.clone()
    }
    fn filtered_queue_len(&self) -> usize {
        if self.filter.is_empty() {
            return self.queue.len();
        }
        self.refresh_queue_filter();
        self.queue_filter.borrow().indices.len()
    }
    fn selected_key(&self) -> Option<String> {
        if self.page == 8 {
            self.filtered_queue()
                .get(self.selected)
                .map(|id| format!("download:{id}"))
        } else {
            let indices = self.filtered_indices();
            indices
                .get(self.selected)
                .map(|&i| video_key(&self.list[i]))
        }
    }
    fn keep_selection(&mut self, key: Option<String>) {
        self.selected = if self.page == 8 {
            key.and_then(|key| {
                let indices = self.filtered_queue();
                indices
                    .iter()
                    .position(|id| format!("download:{id}") == key)
            })
            .unwrap_or(0)
        } else {
            key.and_then(|key| {
                let indices = self.filtered_indices();
                indices
                    .iter()
                    .position(|&i| video_key(&self.list[i]) == key)
            })
            .unwrap_or(0)
        };
        self.detail = self
            .detail
            .take()
            .filter(|v| self.selected_key().as_deref() == Some(video_key(v).as_str()));
    }
    fn replace_list(&mut self, list: Vec<Video>, title: String) {
        let keep = (self.loaded_page == (self.page, self.pn))
            .then(|| self.selected_key())
            .flatten();
        self.set_list(list);
        self.heading = title;
        self.loaded_page = (self.page, self.pn);
        self.keep_selection(keep);
        self.detail = None;
    }
    fn paste(&mut self, text: &str) {
        if let Some(Modal::Input {
            value, selected, ..
        }) = &mut self.modal
        {
            value.paste(text);
            *selected = None;
        } else if self.filtering {
            let keep = self.selected_key();
            self.filter.paste(text);
            self.keep_selection(keep);
        }
    }
    fn require_login(&mut self) -> bool {
        if self.demo {
            self.notice = "离线样例不会执行操作".into();
            false
        } else if !self.api.logged_in() {
            self.notice = "此页面/操作需要登录；L 扫码，Esc 返回公开页面".into();
            false
        } else {
            true
        }
    }
    fn refresh(&mut self) {
        if self.demo {
            self.notice = "离线样例 · 使用真实终端与 Kitty 图形协议".into();
            return;
        }
        if [3, 5, 6, 7].contains(&self.page) && !self.require_login() {
            self.cancel_read();
            self.clear_list();
            return;
        }
        if self.page == 8 {
            self.cancel_read();
            return;
        }
        let api = self.api.clone();
        let page = self.page;
        let pn = self.pn;
        let query = self.query.clone();
        let up = self.up_search;
        let mid = self.context_mid;
        let folder = self.context_folder;
        let cursor = self.cursors.get(&(page, pn)).cloned().unwrap_or_default();
        self.request(async move {
            load(
                &api,
                LoadRequest {
                    page,
                    pn,
                    query,
                    up,
                    mid,
                    folder,
                    cursor,
                },
            )
            .await
        });
    }
    fn select(&mut self, delta: isize) {
        let len = if self.page == 8 {
            self.filtered_queue_len()
        } else {
            self.filtered_len()
        };
        if len > 0 {
            self.selected = (self.selected as isize + delta).clamp(0, len as isize - 1) as usize;
            self.detail = None;
            self.part = 0;
        }
    }
    fn detail(&mut self) {
        let Some(video) = self.current() else { return };
        if let Some(id) = video
            .bvid
            .strip_prefix("folder:")
            .and_then(|s| s.parse().ok())
        {
            self.context_folder = Some(id);
            self.pn = 1;
            self.refresh();
            return;
        }
        if video.bvid.is_empty() {
            self.context_mid = Some(video.mid);
            self.pn = 1;
            self.refresh();
            return;
        }
        if self.demo {
            self.related = demo_videos();
            self.detail = Some(video);
            return;
        }
        let api = self.api.clone();
        self.request(async move {
            let value = api
                .get("/x/web-interface/view", &[("bvid", video.bvid.clone())])
                .await?;
            let detail = Video::parse(&value);
            let related = api
                .get("/x/web-interface/archive/related", &[("bvid", video.bvid)])
                .await
                .ok()
                .map(|v| model::videos(&v))
                .unwrap_or_default();
            Ok(Message::Detail(Box::new(detail), related))
        });
    }
    fn play(&mut self) {
        if self.demo {
            self.notice = "离线样例不会启动播放".into();
            return;
        }
        if self.player.as_ref().is_some_and(|p| !p.is_finished()) {
            self.notice = "已有 mpv 播放；关闭该播放器后再启动".into();
            return;
        }
        let Some(video) = self.current() else { return };
        let cid = video.pages.get(self.part).map_or(video.cid, |p| p.cid);
        if cid == 0 {
            self.notice = "先按 Enter 加载视频详情，再按 p".into();
            self.detail();
            return;
        }
        let api = self.api.clone();
        let config = self.config.clone();
        let quality = self.quality;
        let messages = self.play_tx.clone();
        self.player = Some(tokio::spawn(async move {
            if let Err(e) =
                media::play(api, video, cid, quality, config, false, messages.clone()).await
            {
                let _ = messages.send(e.to_string());
            }
        }));
        self.notice = "正在解析播放地址…".into();
    }
    fn enqueue(&mut self, mode: char) {
        if self.demo {
            self.notice = "离线样例不会下载".into();
            return;
        }
        let Some(video) = self.current() else { return };
        if video.cid == 0 && video.pages.is_empty() {
            self.detail();
            self.notice = "先加载详情，再按下载键".into();
            return;
        }
        let entries: Vec<(Video, u64)> = match mode {
            'A' => {
                if video.pages.is_empty() {
                    vec![(video.clone(), video.cid)]
                } else {
                    video.pages.iter().map(|p| (video.clone(), p.cid)).collect()
                }
            }
            'G' => {
                if video.collection.is_empty() {
                    self.notice = "当前视频没有可下载合集".into();
                    return;
                }
                video
                    .collection
                    .iter()
                    .cloned()
                    .map(|v| {
                        let cid = v.cid;
                        (v, cid)
                    })
                    .collect()
            }
            _ => vec![(
                video.clone(),
                video.pages.get(self.part).map_or(video.cid, |p| p.cid),
            )],
        };
        for (video, cid) in entries.into_iter().take(500) {
            let id = self.queue.len();
            self.push_queue_item(QueueItem {
                title: format!(
                    "{} · CID{cid}{}",
                    video.title,
                    if mode == 'a' { " · 音频" } else { "" }
                ),
                state: "等待中".into(),
                bytes: 0,
            });
            let _ = self.download.send(Download {
                id,
                video,
                cid,
                quality: self.quality,
                audio_only: mode == 'a',
                directory: self.config.download_dir.clone(),
            });
        }
        self.notice = "已加入下载队列 · 9 查看".into();
    }
    fn action(&mut self, key: char) {
        if !self.require_login() {
            return;
        }
        let Some(video) = self.current() else { return };
        if video.aid == 0 {
            self.notice = "请先 Enter 载入视频详情".into();
            return;
        }
        if key == 'c' {
            self.modal = Some(Modal::Confirm(video));
            return;
        }
        if key == 'f' {
            let api = self.api.clone();
            let target = video.clone();
            self.request(
                async move { Ok(Message::Folders(folders(&api).await?, true, Some(target))) },
            );
            return;
        }
        let (path, params) = match key {
            'l' => (
                "/x/web-interface/archive/like",
                vec![("aid", video.aid.to_string()), ("like", "1".into())],
            ),
            'w' => (
                "/x/v2/history/toview/add",
                vec![("aid", video.aid.to_string())],
            ),
            _ => return,
        };
        let api = self.api.clone();
        self.independent(async move {
            api.post(path, &params).await?;
            Ok(Message::Notice("操作成功".into()))
        });
    }
    fn quality(&mut self) {
        if self.demo {
            self.modal = Some(Modal::Quality(
                vec![
                    (0, "最高可用".into()),
                    (80, "1080P（需登录）".into()),
                    (64, "720P（需登录）".into()),
                    (16, "360P".into()),
                ],
                0,
            ));
            return;
        }
        let Some(v) = self.current() else { return };
        let cid = v.pages.get(self.part).map_or(v.cid, |p| p.cid);
        if cid == 0 {
            self.detail();
            return;
        }
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.independent(async move {
            let stream = media::resolve(&api, &v, cid, 0).await?;
            let choices = serde_json::to_string(&stream.choices)?;
            let _ = tx.send(Message::Notice(format!("quality:{choices}")));
            Ok(Message::Notice("清晰度只影响下一次播放/下载".into()))
        });
    }
    fn input(&mut self, kind: InputKind) {
        if matches!(kind, InputKind::Filter) {
            self.filter_before = self.filter.clone();
            self.filtering = true;
            return;
        }
        self.modal = Some(Modal::Input {
            kind,
            value: self.query.clone().into(),
            choices: if self.demo {
                vec!["Rust 入门".into(), "终端工作流".into()]
            } else {
                store::history()
            },
            selected: None,
        });
    }
    fn key_modal(&mut self, event: KeyEvent) -> Result<()> {
        let key = event.code;
        let Some(mut modal) = self.modal.take() else {
            return Ok(());
        };
        if matches!(key, KeyCode::Esc) {
            self.cancel_read();
            if matches!(modal, Modal::Qr { .. }) {
                self.polling = false;
            }
            return Ok(());
        }
        if !matches!(modal, Modal::Input { .. })
            && event
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            self.modal = Some(modal);
            return Ok(());
        }
        let mut keep = true;
        match &mut modal {
            Modal::Error(_) => {
                if matches!(key, KeyCode::Enter | KeyCode::Char('q')) {
                    keep = false;
                }
            }
            Modal::Help => {
                if matches!(key, KeyCode::Char('?') | KeyCode::Char('q')) {
                    keep = false;
                }
            }
            Modal::Input {
                kind,
                value,
                choices,
                selected,
            } => match key {
                KeyCode::Enter => {
                    if let Some(i) = *selected {
                        if let Some(s) = choices.get(i) {
                            value.set(s.clone());
                        }
                    }
                    if matches!(kind, InputKind::Filter) {
                        let key = self.selected_key();
                        self.filter = value.clone();
                        self.keep_selection(key);
                    } else {
                        self.query = value.trim().to_string();
                        self.page = 4;
                        self.pn = 1;
                        self.context_mid = None;
                        self.context_folder = None;
                        if !self.query.is_empty() {
                            if !self.demo {
                                store::add_search(&self.query)?;
                            }
                            self.refresh();
                        }
                    }
                    keep = false;
                }
                KeyCode::Down if !choices.is_empty() => {
                    *selected = Some(selected.map_or(0, |i| (i + 1).min(choices.len() - 1)));
                }
                KeyCode::Up => {
                    *selected = selected.map(|i| i.saturating_sub(1));
                }
                KeyCode::Tab if matches!(kind, InputKind::Search) && !self.demo => {
                    let api = self.api.clone();
                    let query = value.to_string();
                    self.request(
                        async move { Ok(Message::Suggestions(api.suggest(&query).await?)) },
                    );
                }
                _ => {
                    if value.handle_key(event) {
                        *selected = None;
                    }
                }
            },
            Modal::Confirm(video) => {
                if key == KeyCode::Char('y') || key == KeyCode::Enter {
                    let api = self.api.clone();
                    let aid = video.aid;
                    self.independent(async move {
                        api.post(
                            "/x/web-interface/coin/add",
                            &[
                                ("aid", aid.to_string()),
                                ("multiply", "1".into()),
                                ("select_like", "0".into()),
                            ],
                        )
                        .await?;
                        Ok(Message::Notice("已投 1 枚硬币".into()))
                    });
                    keep = false;
                } else if key == KeyCode::Char('n') {
                    keep = false;
                }
            }
            Modal::Favourite(folders, selected, target) => match key {
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected = (*selected + 1).min(folders.len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                KeyCode::Enter => {
                    if let Some(folder) = folders.get(*selected) {
                        let api = self.api.clone();
                        let id = folder.id;
                        let aid = target.aid;
                        self.independent(async move {
                            api.post(
                                "/x/v3/fav/resource/deal",
                                &[
                                    ("rid", aid.to_string()),
                                    ("type", "2".into()),
                                    ("add_media_ids", id.to_string()),
                                    ("del_media_ids", String::new()),
                                ],
                            )
                            .await?;
                            Ok(Message::Notice("已加入收藏夹".into()))
                        });
                    }
                    keep = false;
                }
                _ => {}
            },
            Modal::Quality(choices, selected) => match key {
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected = (*selected + 1).min(choices.len().saturating_sub(1))
                }
                KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
                KeyCode::Enter => {
                    if let Some((quality, _)) = choices.get(*selected) {
                        self.quality = *quality;
                    }
                    keep = false;
                }
                _ => {}
            },
            Modal::Qr { .. } => {}
        }
        if keep {
            self.modal = Some(modal);
        }
        Ok(())
    }
    fn key(&mut self, event: KeyEvent) -> Result<bool> {
        let key = event.code;
        if self.modal.is_some() {
            self.key_modal(event)?;
            return Ok(false);
        }
        if self.filtering {
            let keep = self.selected_key();
            let mut changed = false;
            match key {
                KeyCode::Esc => {
                    self.filter = self.filter_before.clone();
                    self.filtering = false;
                    changed = true;
                }
                KeyCode::Enter => self.filtering = false,
                KeyCode::Down => self.select(1),
                KeyCode::Up => self.select(-1),
                KeyCode::PageDown => self.select(10),
                KeyCode::PageUp => self.select(-10),
                _ => changed = self.filter.handle_key(event),
            }
            if changed {
                self.keep_selection(keep);
            }
            return Ok(false);
        }
        if event
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            return Ok(false);
        }
        match key {
            KeyCode::Char('q') => return Ok(true),
            KeyCode::Char('?') => self.modal = Some(Modal::Help),
            KeyCode::Char(c @ '1'..='9') => {
                self.page = c as usize - '1' as usize;
                self.pn = 1;
                self.selected = 0;
                self.detail = None;
                self.filter.clear();
                self.context_mid = None;
                self.context_folder = None;
                self.refresh();
            }
            KeyCode::Down | KeyCode::Char('j') => self.select(1),
            KeyCode::Up | KeyCode::Char('k') => self.select(-1),
            KeyCode::PageDown => {
                self.select(self.list_rect.height.saturating_sub(3).max(1) as isize)
            }
            KeyCode::PageUp => {
                self.select(-(self.list_rect.height.saturating_sub(3).max(1) as isize))
            }
            KeyCode::Home => {
                self.selected = 0;
                self.detail = None;
            }
            KeyCode::End => {
                self.selected = if self.page == 8 {
                    self.filtered_queue_len()
                } else {
                    self.filtered_len()
                }
                .saturating_sub(1);
                self.detail = None;
            }
            KeyCode::Enter => self.detail(),
            KeyCode::Char('p') => self.play(),
            KeyCode::Char('s') => self.input(InputKind::Search),
            KeyCode::Char('/') => self.input(InputKind::Filter),
            KeyCode::Char('[') => self.part = self.part.saturating_sub(1),
            KeyCode::Char(']') => {
                if let Some(v) = self.current() {
                    self.part = (self.part + 1).min(v.pages.len().saturating_sub(1));
                }
            }
            KeyCode::Char('Q') => self.quality(),
            KeyCode::Char('d') => {
                self.config.danmaku = !self.config.danmaku;
                self.notice = format!(
                    "下次播放弹幕：{}（mpv 内 j 切换字幕）",
                    if self.config.danmaku { "开" } else { "关" }
                );
            }
            KeyCode::Char('h') => {
                self.config.report_history = !self.config.report_history;
                self.notice = format!(
                    "下次播放历史回报：{}",
                    if self.config.report_history {
                        "开"
                    } else {
                        "关"
                    }
                );
            }
            KeyCode::Char('u') => {
                if let Some(v) = self.current() {
                    if v.mid != 0 {
                        self.context_mid = Some(v.mid);
                        self.pn = 1;
                        self.refresh();
                    }
                }
            }
            KeyCode::Char('g') => {
                if let Some(v) = self.current() {
                    if !v.collection.is_empty() {
                        self.set_list(v.collection);
                        self.selected = 0;
                        self.detail = None;
                        self.heading = "合集".into();
                    }
                }
            }
            KeyCode::Char('r') if !self.related.is_empty() => {
                self.set_list(self.related.clone());
                self.detail = None;
                self.selected = 0;
                self.heading = "相关推荐".into();
            }
            KeyCode::Char('R') => self.refresh(),
            KeyCode::Char('n') => {
                if [3, 7].contains(&self.page)
                    && self.context_mid.is_none()
                    && self.context_folder.is_none()
                    && !self.cursors.contains_key(&(self.page, self.pn + 1))
                {
                    self.notice = "已经到最后一页 · 当前没有下一页游标".into();
                } else {
                    self.pn += 1;
                    self.refresh();
                }
            }
            KeyCode::Char('N') => {
                self.pn = self.pn.saturating_sub(1).max(1);
                self.refresh();
            }
            KeyCode::Tab if self.page == 4 => {
                self.up_search = !self.up_search;
                self.pn = 1;
                self.refresh();
            }
            KeyCode::Char(c @ ('l' | 'c' | 'f' | 'w')) => self.action(c),
            KeyCode::Char(c @ ('v' | 'a' | 'A' | 'G')) => self.enqueue(c),
            KeyCode::Char('y') => {
                if let Some(v) = self.current() {
                    let encoded = base64::engine::general_purpose::STANDARD.encode(v.link());
                    print!("\x1b]52;c;{encoded}\x07");
                    io::stdout().flush()?;
                    self.notice = "已通过 OSC52 复制链接".into();
                }
            }
            KeyCode::Char('L') => {
                if self.demo {
                    self.notice = "离线样例禁用登录".into();
                } else if self
                    .queue
                    .iter()
                    .any(|item| item.state != "已完成" && !item.state.starts_with("失败："))
                    || self.player.as_ref().is_some_and(|p| !p.is_finished())
                {
                    self.notice = "请先关闭播放器并等待下载完成，再切换登录账号".into();
                } else {
                    self.modal = Some(Modal::Qr {
                        key: String::new(),
                        art: String::new(),
                        status: "正在获取二维码… Esc 取消".into(),
                        last: std::time::Instant::now(),
                    });
                    let api = self.api.clone();
                    self.request(async move {
                        let (url, key) = api.qr_generate().await?;
                        Ok(Message::Qr(url, key))
                    });
                }
            }
            KeyCode::Esc if !self.filter.is_empty() => {
                let keep = self.selected_key();
                self.filter.clear();
                self.keep_selection(keep);
            }
            KeyCode::Esc => {
                self.cancel_read();
                if self.detail.take().is_none() {
                    if self.context_mid.take().is_some() || self.context_folder.take().is_some() {
                        self.pn = 1;
                        self.refresh();
                    } else {
                        self.filter.clear();
                        self.selected = 0;
                    }
                }
            }
            _ => {}
        }
        Ok(false)
    }
    fn apply_message(&mut self, message: Message) -> bool {
        let message = match message {
            Message::Read(id, _) if id != self.read_generation => return false,
            Message::Read(_, inner) => {
                self.loading = false;
                *inner
            }
            other => other,
        };
        match message {
            Message::Read(_, _) => return false,
            Message::Page(list, title) => {
                self.replace_list(list, title);
                self.notice = if self.list.is_empty() {
                    "没有内容；s 搜索 · R 刷新 · L 登录".into()
                } else {
                    format!("{} 项 · 第 {} 页 · n / N 翻页", self.list.len(), self.pn)
                };
            }
            Message::CursorPage {
                page,
                pn,
                list,
                title,
                next,
            } => {
                if let Some(cursor) = next {
                    self.cursors.insert((page, pn + 1), cursor);
                } else {
                    self.cursors.remove(&(page, pn + 1));
                }
                self.replace_list(list, title);
                self.notice = if self.cursors.contains_key(&(page, pn + 1)) {
                    if self.list.is_empty() {
                        format!("本页没有可显示视频 · 第 {} 页 · n 下一页", pn)
                    } else {
                        format!("{} 项 · 第 {} 页 · n 下一页", self.list.len(), pn)
                    }
                } else if self.list.is_empty() {
                    "没有更多内容 · N 返回上一页 · R 刷新".into()
                } else {
                    format!("{} 项 · 第 {} 页 · 已到最后一页", self.list.len(), pn)
                };
            }
            Message::Detail(v, r) => {
                self.detail = Some(*v);
                self.related = r;
                self.part = 0;
                self.notice = "p 播放 · [ / ] 分 P · Q 清晰度 · v 下载".into();
            }
            Message::Folders(folders, picker, target) => {
                if picker {
                    if let Some(video) = target {
                        self.modal = Some(Modal::Favourite(folders, 0, video));
                    }
                } else {
                    self.set_list(
                        folders
                            .into_iter()
                            .map(|f| Video {
                                bvid: format!("folder:{}", f.id),
                                title: f.title,
                                views: f.count,
                                up: "收藏夹 · Enter 打开".into(),
                                ..Default::default()
                            })
                            .collect(),
                    );
                    self.heading = "收藏夹".into();
                    self.selected = 0;
                }
            }
            Message::Cover(url, bytes) => {
                if self.current().is_some_and(|v| v.cover == url) {
                    match encode_image(&bytes) {
                        Ok(png) => self.image = Some(CoverImage::new(url, png)),
                        Err(_) => {
                            self.image = None;
                        }
                    }
                }
            }
            Message::Qr(url, key) => match qr_art(&url) {
                Ok(art) => {
                    self.modal = Some(Modal::Qr {
                        key,
                        art,
                        status: "用哔哩哔哩 App 扫码，并在手机确认".into(),
                        last: std::time::Instant::now(),
                    })
                }
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.modal = Some(Modal::Error(e.to_string()));
                }
            },
            Message::Login(cookie) => {
                if matches!(self.modal, Some(Modal::Qr { .. })) {
                    match store::save_cookie(&cookie).and_then(|_| Api::new(cookie)) {
                        Ok(api) => {
                            self.api = api;
                            self.modal = None;
                            self.notice = "登录成功 · 登录状态已保存".into();
                            let (tx, rx) = mpsc::unbounded_channel();
                            let (updates, progress) = mpsc::unbounded_channel();
                            self.download = tx;
                            self.progress = progress;
                            self.jobs.push(tokio::spawn(media::download_worker(
                                self.api.clone(),
                                rx,
                                updates,
                            )));
                        }
                        Err(e) => {
                            self.error = Some(e.to_string());
                            self.modal = Some(Modal::Error(e.to_string()));
                        }
                    }
                }
                self.polling = false;
            }
            Message::Suggestions(s) => {
                if let Some(Modal::Input {
                    choices, selected, ..
                }) = &mut self.modal
                {
                    *choices = s.into_iter().map(|s| model::clean(&s)).collect();
                    *selected = None;
                }
            }
            Message::Error(error) => {
                self.error = Some(error.clone());
                self.notice = error.clone();
                self.polling = false;
                self.modal = Some(Modal::Error(error));
            }
            Message::Notice(s) => {
                if let Some(raw) = s.strip_prefix("quality:") {
                    if let Ok(mut q) = serde_json::from_str::<Vec<(u64, String)>>(raw) {
                        q.insert(0, (0, "最高可用（按当前登录权限）".into()));
                        self.modal = Some(Modal::Quality(q, 0));
                    }
                } else if let Some(status) = s.strip_prefix("qr-expired:") {
                    self.polling = false;
                    if let Some(Modal::Qr {
                        key,
                        status: s,
                        last,
                        ..
                    }) = &mut self.modal
                    {
                        key.clear();
                        *s = status.into();
                        *last = std::time::Instant::now();
                    }
                } else if let Some(status) = s.strip_prefix("qr:") {
                    self.polling = false;
                    if let Some(Modal::Qr {
                        status: s, last, ..
                    }) = &mut self.modal
                    {
                        *s = status.into();
                        *last = std::time::Instant::now();
                    }
                } else {
                    if let Some(Modal::Qr { key, status, .. }) = &mut self.modal {
                        if key.is_empty() {
                            *status = s.clone();
                        }
                    }
                    self.notice = s;
                }
            }
        }
        true
    }
    fn receive(&mut self) -> bool {
        let mut dirty = false;
        while let Ok(message) = self.rx.try_recv() {
            dirty |= self.apply_message(message);
        }
        while let Ok(progress) = self.progress.try_recv() {
            self.set_queue_progress(progress.id, progress.state, progress.bytes);
            dirty = true;
        }
        while let Ok(s) = self.play_notice.try_recv() {
            self.notice = s;
            dirty = true;
        }
        dirty
    }
    fn poll_qr(&mut self) {
        if !self.focused {
            return;
        }
        let key = if let Some(Modal::Qr { key, last, .. }) = &self.modal {
            if !key.is_empty() && last.elapsed() >= Duration::from_secs(3) && !self.polling {
                Some(key.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(key) = key {
            self.polling = true;
            let api = self.api.clone();
            self.request(async move {
                match api.qr_poll(&key).await {
                    Ok((0, Some(c))) => Ok(Message::Login(c)),
                    Ok((86038, _)) => Ok(Message::Notice(
                        "qr-expired:二维码过期，Esc 后按 L 重新生成".into(),
                    )),
                    Ok((code, _)) => Ok(Message::Notice(format!(
                        "qr:{}",
                        match code {
                            86101 => "等待扫码".to_owned(),
                            86090 => "已扫码，请在手机确认".to_owned(),
                            _ => format!("二维码状态 {code}，请稍后重试"),
                        }
                    ))),
                    Err(e) => Err(e),
                }
            });
        }
    }
    fn request_cover(&mut self, width: u16) {
        if !self.focused || self.demo || !self.kitty || width < 110 || self.modal.is_some() {
            return;
        }
        let Some(video) = self.current() else { return };
        if video.cover.is_empty() || video.cover == self.image_requested {
            return;
        }
        self.image_requested = video.cover.clone();
        let api_url = video.cover;
        if let Some(job) = self.cover_job.take() {
            job.abort();
        }
        let tx = self.tx.clone();
        self.cover_job = Some(tokio::spawn(async move {
            let message = match media::cover(&api_url).await {
                Ok(bytes) => Message::Cover(api_url, bytes),
                Err(error) => Message::Notice(format!("封面不可用：{error}")),
            };
            let _ = tx.send(message);
        }));
    }
    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.resume_read =
                self.loading || self.read_job.as_ref().is_some_and(|job| !job.is_finished());
            self.cancel_read();
            self.loading = false;
            self.polling = false;
            // The window lost the image when it lost focus; repaint it when the
            // window comes back instead of trusting the stale placement.
            self.painted_cover = None;
            if let Some(job) = self.cover_job.take() {
                if !job.is_finished() {
                    job.abort();
                    self.image_requested.clear();
                }
            }
        } else {
            if let Some(Modal::Qr { key, last, .. }) = &mut self.modal {
                *last = std::time::Instant::now();
                if key.is_empty() && self.resume_read {
                    let api = self.api.clone();
                    self.request(async move {
                        let (url, key) = api.qr_generate().await?;
                        Ok(Message::Qr(url, key))
                    });
                }
            } else if self.resume_read && self.modal.is_none() {
                self.refresh();
            }
            self.resume_read = false;
        }
    }
    fn handle_event(&mut self, event: Event) -> Result<bool> {
        match event {
            Event::FocusLost => {
                self.focus(false);
                delete_image()?;
            }
            Event::FocusGained => self.focus(true),
            Event::Key(key) if key.kind != KeyEventKind::Release && self.key(key)? => {
                return Ok(true);
            }
            Event::Resize(_, _) => {
                // Kitty does not guarantee that a placement survives a resize;
                // re-upload it on the next frame.
                self.painted_cover = None;
            }
            Event::Paste(text) => self.paste(&text),
            Event::Mouse(mouse) if self.modal.is_none() => match mouse.kind {
                MouseEventKind::ScrollDown => self.select(1),
                MouseEventKind::ScrollUp => self.select(-1),
                MouseEventKind::Down(event::MouseButton::Left) => {
                    let tab = self
                        .tab_areas
                        .iter()
                        .position(|area| area.contains((mouse.column, mouse.row).into()));
                    if let Some(page) = tab {
                        self.page = page;
                        self.pn = 1;
                        self.context_mid = None;
                        self.context_folder = None;
                        self.detail = None;
                        self.selected = 0;
                        self.filter.clear();
                        self.filtering = false;
                        self.refresh();
                    } else if self.list_body.contains((mouse.column, mouse.row).into()) {
                        self.selected = self.list_offset
                            + usize::from(mouse.row.saturating_sub(self.list_body.y));
                        let len = if self.page == 8 {
                            self.filtered_queue_len()
                        } else {
                            self.filtered_len()
                        };
                        self.selected = self.selected.min(len.saturating_sub(1));
                        self.detail = None;
                    }
                }
                _ => {}
            },
            _ => {}
        }
        Ok(false)
    }
    fn sync_notice(&mut self) {
        if self.notice != self.last_notice {
            let tone = if self.error.as_ref() == Some(&self.notice) {
                ui::Tone::Error
            } else if self.notice.starts_with("已") || self.notice.starts_with("登录成功") {
                ui::Tone::Success
            } else if self.notice.contains("需要")
                || self.notice.contains("请先")
                || self.notice.contains("不可用")
                || self.notice.contains("禁用")
            {
                ui::Tone::Warning
            } else {
                ui::Tone::Info
            };
            self.notice_display.set(self.notice.clone(), tone);
            self.last_notice = self.notice.clone();
        }
    }
    pub async fn run(mut self) -> Result<()> {
        let (mut terminal, _guard) = ui::terminal()?;
        // The canvas is Color::Reset on purpose: Kitty's translucent deep
        // background (the same one every other Mayon TUI uses) shows through.
        // Setting OSC 11 here would paint the whole page an opaque BG rectangle
        // and make Bilibili the only tool with a visible colour block.
        if !self.demo {
            // Paint the waiting shell before fetching the anonymous device id.
            // The id is only needed for API requests, so a slow (or dead)
            // /x/frontend/finger/spi round trip must not keep the alternate
            // screen empty; the first frame is drawn before that request.
            terminal.draw(|frame| self.draw(frame))?;
            if let Err(error) = self.api.initialize().await {
                self.notice = format!("设备标识暂不可用：{error}");
            }
        }
        self.refresh();
        let mut dirty = true;
        let mut events = event::EventStream::new();
        loop {
            dirty |= self.receive();
            self.sync_notice();
            if self.focused {
                self.poll_qr();
                self.request_cover(terminal.size()?.width);
                if dirty {
                    terminal.draw(|frame| self.draw(frame))?;
                    self.paint_cover()?;
                    dirty = false;
                }
            }
            let qr = if self.focused && !self.polling {
                match &self.modal {
                    Some(Modal::Qr { key, last, .. }) if !key.is_empty() => {
                        Some(*last + Duration::from_secs(3))
                    }
                    _ => None,
                }
            } else {
                None
            };
            let deadline = if self.focused {
                self.notice_display.deadline().into_iter().chain(qr).min()
            } else {
                None
            };
            let wake = async {
                match deadline {
                    Some(t) => tokio::time::sleep_until(t.into()).await,
                    None => std::future::pending::<()>().await,
                }
            };
            tokio::select! {
                event=events.next()=> {
                    let Some(event)=event else{break};
                    if self.handle_event(event?)? {break;}
                    dirty=true;
                }
                Some(message)=self.rx.recv()=>{dirty|=self.apply_message(message);}
                Some(progress)=self.progress.recv()=>{
                    self.set_queue_progress(progress.id, progress.state, progress.bytes);
                    dirty=true;
                }
                Some(notice)=self.play_notice.recv()=>{self.notice=notice;dirty=true;}
                _=wake=>{
                    if self.notice_display.expire() {self.notice.clear();self.last_notice.clear();}
                    self.poll_qr();dirty=true;
                }
            }
        }
        delete_image()?;
        Ok(())
    }
    fn draw(&mut self, frame: &mut Frame) {
        self.sync_notice();
        self.image_rect = None;
        let chrome = self.chrome();
        let layout = ui::shell::shell(frame, frame.area(), &chrome);
        self.tab_areas = layout.tab_areas;
        if layout.too_small {
            self.list_rect = Rect::default();
            self.list_body = Rect::default();
            return;
        }
        if self.page == 8 {
            self.draw_downloads(frame, layout.body);
        } else {
            let wide = layout.body.width >= 110 && self.current().is_some();
            if wide {
                let parts =
                    Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)])
                        .spacing(1)
                        .split(layout.body);
                self.draw_list(frame, parts[0]);
                self.draw_detail(frame, parts[1]);
            } else if self.detail.is_some() {
                self.draw_detail(frame, layout.body);
            } else {
                self.draw_list(frame, layout.body);
            }
        }
        if self.filtering {
            // Keep the five-second notice visible: the input takes the footer
            // space the hint would use, not the whole row.
            let mut footer = layout.footer;
            if let Some((text, tone)) = self.notice_display.visible() {
                let text = text::clip(text, layout.footer.width.saturating_sub(6) as usize);
                let cells = text::width(tone.symbol()) + 1 + text::width(&text);
                let start = layout
                    .footer
                    .right()
                    .saturating_sub(1 + u16::try_from(cells).unwrap_or(u16::MAX));
                footer.width = start.saturating_sub(layout.footer.x + 3);
            }
            ui::widgets::filter_bar(
                frame,
                footer,
                "过滤",
                &self.filter,
                "输入后 Enter 保留 · Esc 恢复",
            );
        }
        if self.modal.is_some() {
            self.draw_modal(frame);
        }
    }

    /// Shell description for the current frame: title, underlined page tabs, a
    /// short right-hand status context and the mode-dependent hint.
    fn chrome(&self) -> Shell<'static> {
        let logged_in = !self.demo && self.api.logged_in();
        let tone = if logged_in { Tone::Success } else { Tone::Info };
        let auth = if self.demo {
            "离线样例"
        } else if self.api.logged_in() {
            "已登录"
        } else {
            "游客"
        };
        let mut context = vec![if logged_in {
            // Strong symbol, quiet word: the login state stays legible without
            // painting a saturated word in the header.
            Span::styled(tone.symbol(), Style::default().fg(tone.color()))
        } else {
            ui::muted(auth)
        }];
        if logged_in {
            context.push(Span::styled(
                format!(" {auth}"),
                Style::default().fg(tone.dim_color()),
            ));
        }
        context.push(ui::muted(format!(
            " · 弹幕 {}",
            if self.config.danmaku { "开" } else { "关" }
        )));
        if !self.query.is_empty() {
            context.push(ui::muted(format!(
                " · 搜索 {}{}",
                text::clip(&self.query, 12),
                if self.up_search { " · UP" } else { "" }
            )));
        } else if !self.queue.is_empty() {
            context.push(ui::muted(format!(" · 下载 {} 项", self.queue.len())));
        }
        Shell::new("Bilibili")
            .tabs(&TABS, self.page)
            .context(context)
            .hint(self.hint())
            .notice(
                self.notice_display
                    .visible()
                    .map(|(text, tone)| (tone, text.to_owned())),
            )
    }

    fn hint(&self) -> &'static str {
        if self.filtering {
            // filter_bar() replaces the footer hint while editing.
            ""
        } else if matches!(self.modal, Some(Modal::Input { .. })) {
            if self.demo {
                "Enter 搜索  ↑/↓ 历史  Esc 取消"
            } else {
                "Enter 搜索  ↑/↓ 历史  Tab 建议  Esc 取消"
            }
        } else if matches!(self.modal, Some(Modal::Error(_))) {
            "Enter 关闭  Esc 关闭"
        } else if matches!(self.modal, Some(Modal::Help)) {
            "?/Esc 关闭帮助"
        } else if matches!(self.modal, Some(Modal::Qr { .. })) {
            "Esc 取消登录"
        } else if self.modal.is_some() {
            "↑/↓ 选择  Enter 确认  Esc 取消"
        } else if self.page == 8 {
            "↑/↓ 选择  / 过滤  1–9 切页  ? 帮助  q 退出"
        } else if self.filtered_len() == 0 {
            "/ 过滤  s 搜索  R 刷新  L 登录  ? 帮助  q 退出"
        } else if self.demo {
            "Enter 详情  / 过滤  s 搜索  ↑/↓ 选择  ? 帮助  q 退出"
        } else {
            "Enter 详情  p 播放  s 搜索  / 过滤  v 下载  ? 帮助  q 退出"
        }
    }

    /// Start index and length of the data-row window that can be shown. The
    /// previous frame's data-row height is the window size, so a 500-entry
    /// download queue or a long season only rebuilds the ~20 visible rows per
    /// frame. The first frame has no height yet and builds everything once.
    fn row_window(&self, shown: usize, visible: usize) -> (usize, usize) {
        if visible == 0 || shown <= visible {
            return (0, shown);
        }
        let start = self
            .selected
            .saturating_sub(visible - 1)
            .min(shown - visible);
        (start, visible)
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        // Column budget follows the terminal, not the (possibly split) card: the
        // spec hides secondary columns below 100 columns of terminal width.
        let terminal_width = frame.area().width;
        let full = terminal_width >= 100;
        let medium = terminal_width >= 84;
        let headers: Vec<(&str, Alignment)> = if full {
            vec![
                ("标题", Alignment::Left),
                ("UP 主", Alignment::Left),
                ("播放", Alignment::Right),
                ("时长", Alignment::Right),
            ]
        } else if medium {
            vec![
                ("标题", Alignment::Left),
                ("UP 主", Alignment::Left),
                ("播放", Alignment::Right),
            ]
        } else {
            vec![("标题", Alignment::Left), ("UP 主", Alignment::Left)]
        };
        let widths: Vec<Constraint> = if full {
            vec![
                Constraint::Min(14),
                Constraint::Length(20),
                Constraint::Length(8),
                Constraint::Length(7),
            ]
        } else if medium {
            vec![
                Constraint::Min(14),
                Constraint::Length(14),
                Constraint::Length(8),
            ]
        } else {
            vec![Constraint::Min(14), Constraint::Length(12)]
        };
        let indices = self.filtered_indices();
        let shown = indices.len();
        let total = self.list.len();
        let (start, window) = self.row_window(shown, usize::from(self.list_body.height));
        let matcher = Matcher::new(&self.filter);
        let rows = indices[start..start + window]
            .iter()
            .map(|&index| {
                let video = &self.list[index];
                let mut row = vec![
                    self.search.highlight(&matcher, &video.title),
                    self.search.highlight(&matcher, &video.up),
                ];
                if medium {
                    row.push(ui::numeric(model::count(video.views)));
                }
                if full {
                    row.push(ui::numeric(video.duration.clone()));
                }
                row
            })
            .collect::<Vec<_>>();
        let mut title = self.heading.clone();
        if !self.filter.is_empty() {
            title.push_str(&format!(" · /{}", self.filter));
        }
        title.push_str(&format!(" · 第 {} 页", self.pn));
        if self.loading {
            title.push_str(" · 加载中…");
        } else if self.error.is_some() {
            title.push_str(" · × 请求失败");
        }
        let title = text::clip(&title, area.width.saturating_sub(4) as usize);
        let table = DataTable::new(&title, &headers, &widths, rows)
            .count(Some(ui::muted(format!("{shown}/{total}"))))
            .selected((shown > 0).then(|| self.selected.min(shown - 1).saturating_sub(start)))
            // Single list panel: keep the bright blue selection but draw no
            // frame, so the page reads as a frameless list plus a detail column.
            .outline(false);
        let geometry = table.draw(frame, area);
        self.list_rect = area;
        self.list_body = Rect::new(
            area.x + 2,
            geometry.body.y,
            area.width.saturating_sub(4),
            geometry.body.height,
        );
        self.list_offset = start + geometry.offset;
        if shown == 0 {
            let (state, details) = if self.loading {
                (
                    ListState::Loading,
                    vec!["正在请求 B 站；Esc 取消本次请求".to_owned()],
                )
            } else if let Some(error) = &self.error {
                (
                    ListState::Error,
                    vec![
                        text::clip(&error.replace('\n', " · "), area.width as usize),
                        "R 重试 · s 搜索 · L 登录".to_owned(),
                    ],
                )
            } else if !self.filter.is_empty() {
                (
                    ListState::Empty,
                    vec![
                        format!("过滤：{}", self.filter),
                        "Esc 清除过滤 · / 修改".to_owned(),
                    ],
                )
            } else {
                (
                    ListState::Empty,
                    vec![if self.page == 4 {
                        "s 输入搜索词 · Tab 视频 / UP 主".to_owned()
                    } else {
                        "R 刷新 · s 搜索 · L 登录；访客可浏览推荐、热门和排行".to_owned()
                    }],
                )
            };
            let inner = Rect::new(
                area.x + 2,
                geometry.body.y,
                area.width.saturating_sub(4),
                geometry.body.height,
            );
            self.empty(frame, inner, state, &details);
        }
    }

    fn draw_downloads(&mut self, frame: &mut Frame, area: Rect) {
        let full = frame.area().width >= 100;
        let headers: Vec<(&str, Alignment)> = vec![
            ("内容", Alignment::Left),
            ("状态", Alignment::Left),
            ("已传输", Alignment::Right),
        ];
        let widths: Vec<Constraint> = if full {
            vec![
                Constraint::Min(12),
                Constraint::Length(16),
                Constraint::Length(12),
            ]
        } else {
            vec![
                Constraint::Min(12),
                Constraint::Length(14),
                Constraint::Length(10),
            ]
        };
        let ids = self.filtered_queue();
        let shown = ids.len();
        let total = self.queue.len();
        let (start, window) = self.row_window(shown, usize::from(self.list_body.height));
        let matcher = Matcher::new(&self.filter);
        let rows = {
            ids[start..start + window]
                .iter()
                .map(|index| {
                    let item = &self.queue[*index];
                    let tone = if item.state.starts_with("失败") {
                        Tone::Error
                    } else if item.state == "已完成" {
                        Tone::Success
                    } else {
                        Tone::Info
                    };
                    vec![
                        self.search.highlight(&matcher, &item.title),
                        Line::styled(item.state.clone(), Style::default().fg(tone.dim_color())),
                        ui::numeric(format!("{:.1} MiB", item.bytes as f64 / 1048576.)),
                    ]
                })
                .collect::<Vec<_>>()
        };
        let mut title = "下载队列".to_owned();
        if !self.filter.is_empty() {
            title.push_str(&format!(" · /{}", self.filter));
        }
        let title = text::clip(&title, area.width.saturating_sub(4) as usize);
        let table = DataTable::new(&title, &headers, &widths, rows)
            .count(Some(ui::muted(format!("{shown}/{total}"))))
            .selected((shown > 0).then(|| self.selected.min(shown - 1).saturating_sub(start)))
            .outline(false);
        let geometry = table.draw(frame, area);
        self.list_rect = area;
        self.list_body = Rect::new(
            area.x + 2,
            geometry.body.y,
            area.width.saturating_sub(4),
            geometry.body.height,
        );
        self.list_offset = start + geometry.offset;
        if shown == 0 {
            let inner = Rect::new(
                area.x + 2,
                geometry.body.y,
                area.width.saturating_sub(4),
                geometry.body.height,
            );
            self.empty(
                frame,
                inner,
                ListState::Empty,
                &["/ 修改过滤 · Esc 清除；选择视频后 v 下载".to_owned()],
            );
        }
    }

    fn draw_detail(&mut self, frame: &mut Frame, area: Rect) {
        let Some(video) = self.current() else {
            let inner = widgets::card(frame, area, "视频", false);
            self.empty(
                frame,
                inner,
                ListState::Empty,
                &["↑/↓ 选择视频 · Enter 查看详情".to_owned()],
            );
            return;
        };
        let loaded = self.detail.is_some();
        let quality = if self.quality == 0 {
            "AUTO".to_owned()
        } else {
            self.quality.to_string()
        };
        let count = loaded.then(|| {
            ui::muted(format!(
                "P{} / {} · Q{quality}",
                self.part + 1,
                video.pages.len().max(1)
            ))
        });
        let title = if loaded {
            "视频详情"
        } else {
            "视频 · Enter 详情 / p 播放"
        };
        let inner = widgets::card_titled(frame, area, title, false, count);
        if inner.width == 0 || inner.height == 0 {
            return;
        }
        let has_image = self.kitty
            && area.width >= 38
            && frame.area().width >= 110
            && self
                .image
                .as_ref()
                .is_some_and(|image| image.url == video.cover);
        let cover_height = if has_image {
            ((inner.width as f32 * 0.30) as u16)
                .clamp(6, 13)
                .min(inner.height / 2)
        } else {
            0
        };
        let mut y = inner.y;
        if cover_height > 0 {
            // paint_cover() writes the Kitty image over this rect after the frame
            // flush; the rows below stay text so a missing kitty protocol degrades.
            self.image_rect = Some(Rect::new(inner.x, y, inner.width, cover_height));
            y += cover_height + 1;
        }
        let cells = inner.width as usize;
        let mut lines = vec![
            Line::from(Span::styled(
                text::clip(&video.title, cells),
                Style::default().fg(BRIGHTFG),
            )),
            Line::default(),
            Line::from(ui::blue(text::clip(
                &format!("{}  ·  {}", video.up, video.bvid),
                cells,
            ))),
            Line::from(ui::muted(text::clip(
                &format!(
                    "播放 {}    弹幕 {}    赞 {}",
                    model::count(video.views),
                    model::count(video.danmaku),
                    model::count(video.likes)
                ),
                cells,
            ))),
            Line::default(),
        ];
        if loaded {
            lines.push(Line::from(ui::blue(format!(
                "P{} / {}   ·   Q{}",
                self.part + 1,
                video.pages.len().max(1),
                quality
            ))));
            if let Some(part) = video.pages.get(self.part) {
                lines.push(Line::from(text::clip(&part.part, cells)));
            }
            lines.push(Line::default());
            lines.extend(
                video
                    .description
                    .lines()
                    .take(12)
                    .map(|line| Line::from(text::clip(line, cells))),
            );
            if !video.collection.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("合集 · {} 集 · g 浏览 / G 下载", video.collection.len()),
                    Style::default().fg(dim(BLUE)),
                )));
            }
            if !self.related.is_empty() {
                lines.push(Line::from(ui::muted(format!(
                    "相关推荐 · {} 个 · r 应用",
                    self.related.len()
                ))));
            }
        } else {
            lines.push(Line::from(ui::muted("Enter 加载简介、分 P 与相关推荐")));
            lines.push(Line::default());
            lines.push(Line::from(ui::muted("[ / ] 分 P     Q 清晰度")));
            lines.push(Line::from(ui::muted("v 视频下载     a 音频下载")));
            lines.push(Line::from(ui::muted("l 点赞   c 投币   f 收藏")));
            lines.push(Line::from(ui::muted("w 稍后再看     u UP 主页")));
        }
        if !has_image {
            lines.push(Line::default());
            lines.push(Line::from(ui::muted("封面：窄窗或非 Kitty 时使用文字")));
        }
        frame.render_widget(
            Paragraph::new(lines)
                .style(widgets::body_style_for(false))
                .wrap(Wrap { trim: false }),
            Rect::new(inner.x, y, inner.width, inner.bottom().saturating_sub(y)),
        );
    }

    fn draw_modal(&self, frame: &mut Frame) {
        let Some(modal) = &self.modal else {
            return;
        };
        match modal {
            Modal::Help => ui::modal::help(frame, HELP),
            Modal::Error(error) => ui::modal::error(
                frame,
                "请求失败",
                &format!("{error}\n\nEnter / Esc 关闭；返回列表后 R 重试或 L 登录"),
            ),
            Modal::Input {
                value,
                choices,
                selected,
                ..
            } => {
                let title = if self.demo {
                    "搜索 · ↑/↓ 历史"
                } else {
                    "搜索 · Tab 建议 · ↑/↓ 历史"
                };
                // Tight overlay: search field, one blank row, the history /
                // suggestion rows and the hint row between two outline rows.
                let rows = choices.len().clamp(1, 10);
                let height = u16::try_from(rows)
                    .unwrap_or(u16::MAX)
                    .saturating_add(5)
                    .min(frame.area().height.saturating_sub(2).max(5));
                let rect = ui::modal::centered(frame.area(), 72, height);
                let content = ui::modal::panel(frame, rect, title, Tone::Action);
                if content.width == 0 || content.height < 4 {
                    return;
                }
                ui::modal::field(
                    frame,
                    Rect::new(content.x, content.y, content.width, 1),
                    "搜索词",
                    true,
                    value,
                );
                let available = content.height.saturating_sub(3) as usize;
                if choices.is_empty() && available > 0 {
                    frame.render_widget(
                        Paragraph::new(Span::styled(
                            "输入关键词后 Enter 搜索；↑/↓ 选择历史",
                            Style::default().fg(MUTED),
                        )),
                        Rect::new(content.x, content.y + 2, content.width, 1),
                    );
                }
                for (index, choice) in choices.iter().take(10).take(available).enumerate() {
                    let is_selected = *selected == Some(index);
                    frame.render_widget(
                        Paragraph::new(Line::from(vec![
                            ui::widgets::row_marker(is_selected, true),
                            Span::styled(
                                text::clip(choice, content.width.saturating_sub(2) as usize),
                                Style::default().fg(if is_selected { BLUE } else { MUTED }),
                            ),
                        ])),
                        Rect::new(
                            content.x,
                            content.y + 2 + u16::try_from(index).unwrap_or(u16::MAX),
                            content.width,
                            1,
                        ),
                    );
                }
                frame.render_widget(
                    Paragraph::new("Enter 搜索  Esc 取消")
                        .style(Style::default().fg(MUTED))
                        .alignment(Alignment::Right),
                    Rect::new(content.x, content.bottom() - 1, content.width, 1),
                );
            }
            Modal::Confirm(video) => ui::modal::confirm(
                frame,
                "确认投币",
                &format!("{}\n\n向该视频投 1 枚硬币？", text::clip(&video.title, 56)),
            ),
            Modal::Favourite(folders, selected, target) => {
                let mut lines = vec![
                    Line::from(ui::muted(text::clip(
                        &format!("视频：{}", target.title),
                        48,
                    ))),
                    Line::default(),
                ];
                if folders.is_empty() {
                    lines.push(Line::from(vec![
                        Span::styled("! ", Style::default().fg(dim(YELLOW))),
                        Span::styled(
                            "没有收藏夹，请先在官方客户端创建",
                            Style::default().fg(BRIGHTFG),
                        ),
                    ]));
                } else {
                    lines.extend(folders.iter().enumerate().map(|(index, folder)| {
                        let is_selected = index == *selected;
                        Line::from(vec![
                            ui::widgets::row_marker(is_selected, true),
                            Span::styled(
                                text::clip(&folder.title, 40),
                                Style::default().fg(if is_selected { BRIGHTFG } else { FG }),
                            ),
                            ui::muted(format!(" · {} 项", folder.count)),
                        ])
                    }));
                }
                self.text_modal(
                    frame,
                    "收藏到 · j/k 选择 · Enter 确认",
                    Tone::Action,
                    lines,
                    "Enter 确认  Esc 取消",
                );
            }
            Modal::Quality(choices, selected) => {
                let lines = choices
                    .iter()
                    .enumerate()
                    .map(|(index, (quality, name))| {
                        let is_selected = index == *selected;
                        Line::from(vec![
                            ui::widgets::row_marker(is_selected, true),
                            Span::styled(
                                text::clip(name, 40),
                                Style::default().fg(if is_selected { BRIGHTFG } else { FG }),
                            ),
                            ui::muted(format!(" · Q{quality}")),
                        ])
                    })
                    .collect::<Vec<_>>();
                self.text_modal(
                    frame,
                    "清晰度 · j/k 选择 · Enter 确认",
                    Tone::Action,
                    lines,
                    "Enter 确认  Esc 取消",
                );
            }
            Modal::Qr { art, status, .. } => {
                let area = frame.area();
                let art_width = art.lines().next().map_or(50, text::width);
                let art_height = u16::try_from(art.lines().count()).unwrap_or(u16::MAX);
                let width = (u16::try_from(art_width)
                    .unwrap_or(u16::MAX)
                    .saturating_add(4))
                .max(58)
                .min(area.width.saturating_sub(2).max(4));
                // Tight overlay: the QR matrix plus one status row between the
                // two outline rows; no spare blank line below the code.
                let status_row = u16::from(!status.is_empty());
                let height = art_height
                    .saturating_add(status_row)
                    .saturating_add(2)
                    .min(area.height.saturating_sub(2).max(4));
                let rect = ui::modal::centered(area, width, height);
                let content = ui::modal::panel(frame, rect, "手机扫码登录", Tone::Action);
                if content.width == 0 || content.height == 0 {
                    return;
                }
                let clipped = art
                    .lines()
                    .next()
                    .is_some_and(|line| text::width(line) > content.width as usize);
                if clipped || art_height.saturating_add(status_row) > content.height {
                    frame.render_widget(
                        Paragraph::new("请放大终端以完整显示二维码\n\nEsc 取消登录")
                            .style(Style::default().fg(dim(YELLOW)))
                            .wrap(Wrap { trim: false }),
                        content,
                    );
                    return;
                }
                let art_rect = Rect::new(
                    content.x,
                    content.y,
                    content.width,
                    art_height.min(content.height),
                );
                frame.render_widget(
                    // The quiet zone is drawn with bright blocks; the dark
                    // modules fall through to the canvas instead of a black
                    // fill, so the overlay stays unfilled like every other one.
                    Paragraph::new(art.clone()).style(Style::default().fg(BRIGHTFG)),
                    art_rect,
                );
                let tone = if status.contains("过期") {
                    Tone::Warning
                } else {
                    Tone::Action
                };
                if status_row > 0 {
                    frame.render_widget(
                        Paragraph::new(Line::from(vec![
                            Span::styled(
                                format!("{} ", tone.symbol()),
                                Style::default().fg(tone.color()),
                            ),
                            Span::styled(
                                text::clip(status, content.width.saturating_sub(2) as usize),
                                Style::default().fg(FG),
                            ),
                        ])),
                        Rect::new(content.x, content.y + art_height, content.width, status_row),
                    );
                }
            }
        }
    }

    /// Centered muted detail lines below a tone-colored state label. The shared
    /// `empty_state` renders one hint line; list errors keep two (cause + retry)
    /// and filter empties keep the current filter visible, so they need a tiny
    /// vertical stack that still matches the shared empty-state styling.
    fn empty(&self, frame: &mut Frame, area: Rect, state: ListState, details: &[String]) {
        if area.width < 4 || area.height == 0 {
            return;
        }
        let mut lines = vec![Line::from(vec![
            Span::styled(
                format!("{} ", state.symbol()),
                Style::default().fg(state.tone().color()),
            ),
            Span::styled(state.label(), Style::default().fg(BRIGHTFG)),
        ])];
        lines.extend(details.iter().map(|detail| {
            Line::styled(
                text::clip(detail, area.width as usize),
                Style::default().fg(MUTED),
            )
        }));
        if lines.len() as u16 > area.height {
            lines.truncate(area.height as usize);
        }
        let height = lines.len() as u16;
        let y = area.y + area.height.saturating_sub(height) / 2;
        frame.render_widget(
            Paragraph::new(lines).alignment(Alignment::Center),
            Rect::new(area.x, y, area.width, height),
        );
    }

    /// Small centered choice list with a `SURFACE` card, one-cell padding and a
    /// right-aligned muted hint. Used by the per-action pickers so they match the
    /// shared overlays instead of growing their own borders.
    fn text_modal(
        &self,
        frame: &mut Frame,
        title: &str,
        tone: Tone,
        body: Vec<Line<'static>>,
        hint: &str,
    ) {
        let area = frame.area();
        if area.width < 6 || area.height < 5 {
            return;
        }
        let width = 60u16.min(area.width.saturating_sub(4));
        let rows = body.len().min(area.height.saturating_sub(4) as usize);
        let height = u16::try_from(rows)
            .unwrap_or(u16::MAX)
            .saturating_add(3)
            .min(area.height);
        let rect = ui::modal::centered(area, width, height);
        let content = ui::modal::panel(frame, rect, title, tone);
        if content.width == 0 || content.height < 2 {
            return;
        }
        frame.render_widget(
            Paragraph::new(body),
            Rect::new(
                content.x,
                content.y,
                content.width,
                content.height.saturating_sub(1),
            ),
        );
        if !hint.is_empty() {
            frame.render_widget(
                // MUTED on SURFACE is only 4.03:1; overlay hints use FG.
                Paragraph::new(text::clip(hint, content.width as usize))
                    .style(Style::default().fg(FG))
                    .alignment(Alignment::Right),
                Rect::new(content.x, content.bottom() - 1, content.width, 1),
            );
        }
    }

    /// Uploads the selected cover when the placement on screen no longer
    /// matches the frame. Returns whether anything was written to the terminal.
    fn paint_cover(&mut self) -> Result<()> {
        let mut stdout = io::stdout().lock();
        self.paint_cover_to(&mut stdout).map(drop)
    }

    fn paint_cover_to(&mut self, out: &mut impl Write) -> Result<bool> {
        let target = match (self.modal.is_some(), self.image_rect, self.image.as_ref()) {
            (false, Some(rect), Some(image)) => Some((image.url.as_str(), &image.encoded, rect)),
            _ => None,
        };
        let Some((url, encoded, rect)) = target else {
            return if self.painted_cover.take().is_some() {
                delete_image_to(out)?;
                Ok(true)
            } else {
                Ok(false)
            };
        };
        if self
            .painted_cover
            .as_ref()
            .is_some_and(|painted| painted.rect == rect && painted.url == url)
        {
            return Ok(false);
        }
        delete_image_to(out)?;
        write_kitty_image(out, rect, encoded)?;
        self.painted_cover = Some(PaintedCover {
            url: url.to_owned(),
            rect,
        });
        Ok(true)
    }
}
fn write_kitty_image(out: &mut impl Write, rect: Rect, encoded: &str) -> Result<()> {
    write!(out, "\x1b7\x1b[{};{}H", rect.y + 1, rect.x + 1)?;
    let chunks = encoded.as_bytes().chunks(4096);
    let total = chunks.len();
    for (i, chunk) in chunks.enumerate() {
        if i == 0 {
            write!(
                out,
                "\x1b_Ga=T,f=100,i=42,c={},r={},q=2,m={};",
                rect.width,
                rect.height,
                usize::from(i + 1 < total)
            )?;
        } else {
            write!(out, "\x1b_Gm={};", usize::from(i + 1 < total))?;
        }
        out.write_all(chunk)?;
        out.write_all(b"\x1b\\")?;
    }
    out.write_all(b"\x1b8")?;
    out.flush()?;
    Ok(())
}
fn video_key(video: &Video) -> String {
    if video.bvid.is_empty() {
        format!("up:{}", video.mid)
    } else {
        video.bvid.clone()
    }
}
fn delete_image() -> Result<()> {
    let mut stdout = io::stdout().lock();
    delete_image_to(&mut stdout)
}
fn delete_image_to(out: &mut impl Write) -> Result<()> {
    out.write_all(b"\x1b_Ga=d,d=I,i=42,q=2\x1b\\")?;
    out.flush()?;
    Ok(())
}
fn encode_image(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut reader = image::ImageReader::new(IoCursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode()?.thumbnail(640, 360);
    let mut png = IoCursor::new(Vec::new());
    decoded.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}
fn qr_art(url: &str) -> Result<String> {
    use qrcode::{Color, QrCode};
    let qr = QrCode::new(url)?;
    let width = qr.width();
    let quiet = 4;
    let size = width + quiet * 2;
    let dark = |x: usize, y: usize| {
        x >= quiet
            && y >= quiet
            && x < width + quiet
            && y < width + quiet
            && qr[(x - quiet, y - quiet)] == Color::Dark
    };
    let mut out = String::new();
    for y in (0..size).step_by(2) {
        for x in 0..size {
            out.push(match (dark(x, y), y + 1 < size && dark(x, y + 1)) {
                (true, true) => ' ',
                (true, false) => '▄',
                (false, true) => '▀',
                (false, false) => '█',
            });
        }
        out.push('\n');
    }
    Ok(out)
}
fn uid(api: &Api) -> Result<String> {
    api.cookie()
        .split(';')
        .find_map(|p| p.trim().strip_prefix("DedeUserID="))
        .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        .map(str::to_owned)
        .context("登录状态缺少用户 ID，请重新登录")
}
async fn folders(api: &Api) -> Result<Vec<Folder>> {
    let value = api
        .get(
            "/x/v3/fav/folder/created/list-all",
            &[("up_mid", uid(api)?)],
        )
        .await?;
    Ok(value["list"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| Folder {
            id: model::number(&v["id"]),
            title: model::clean(v["title"].as_str().unwrap_or("收藏夹")),
            count: model::number(&v["media_count"]),
        })
        .collect())
}
fn cursor_string(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_u64().map(|n| n.to_string()))
        .or_else(|| value.as_i64().map(|n| n.to_string()))
}
struct LoadRequest {
    page: usize,
    pn: u64,
    query: String,
    up: bool,
    mid: Option<u64>,
    folder: Option<u64>,
    cursor: Cursor,
}
async fn load(api: &Api, request: LoadRequest) -> Result<Message> {
    let LoadRequest {
        page,
        pn,
        query,
        up,
        mid,
        folder,
        cursor,
    } = request;
    if let Some(mid) = mid {
        let value = api
            .signed(
                "/x/space/wbi/arc/search",
                &[
                    ("mid", mid.to_string()),
                    ("pn", pn.to_string()),
                    ("ps", "20".into()),
                    ("order", "pubdate".into()),
                ],
            )
            .await?;
        return Ok(Message::Page(
            model::videos(&value["list"]["vlist"]),
            format!("UP 投稿 · {mid}"),
        ));
    }
    if let Some(folder) = folder {
        let value = api
            .get(
                "/x/v3/fav/resource/list",
                &[
                    ("media_id", folder.to_string()),
                    ("pn", pn.to_string()),
                    ("ps", "20".into()),
                    ("platform", "web".into()),
                ],
            )
            .await?;
        return Ok(Message::Page(
            model::videos(&value["medias"]),
            model::clean(value["info"]["title"].as_str().unwrap_or("收藏夹")),
        ));
    }
    let pagination = [("pn", pn.to_string()), ("ps", "20".into())];
    let (videos, title) = match page {
        0 => {
            let value = api
                .signed(
                    "/x/web-interface/wbi/index/top/feed/rcmd",
                    &[
                        ("ps", "20".into()),
                        ("fresh_type", "3".into()),
                        ("fresh_idx", pn.to_string()),
                        ("fresh_idx_1h", pn.to_string()),
                        ("brush", pn.to_string()),
                    ],
                )
                .await?;
            (model::videos(&value["item"]), "首页推荐".into())
        }
        1 => {
            let value = api.get("/x/web-interface/popular", &pagination).await?;
            (model::videos(&value["list"]), "热门视频".into())
        }
        2 => {
            let value = api
                .get(
                    "/x/web-interface/ranking/v2",
                    &[("rid", "0".into()), ("type", "all".into())],
                )
                .await?;
            let list = model::videos(&value["list"]);
            (
                list.into_iter()
                    .skip((pn.saturating_sub(1) * 20) as usize)
                    .take(20)
                    .collect(),
                "全站排行榜".into(),
            )
        }
        3 => {
            let offset = cursor.offset.clone().unwrap_or_default();
            let value = api
                .get(
                    "/x/polymer/web-dynamic/v1/feed/all",
                    &[("type", "video".into()), ("offset", offset.clone())],
                )
                .await?;
            let list = value["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| {
                    let arc = &item["modules"]["module_dynamic"]["major"]["archive"];
                    if arc.is_null() {
                        return None;
                    }
                    let mut video = Video::parse(arc);
                    let author = &item["modules"]["module_author"];
                    video.up = model::clean(author["name"].as_str().unwrap_or(""));
                    video.mid = model::number(&author["mid"]);
                    video.views = model::number(&arc["stat"]["play"]);
                    Some(video)
                })
                .collect::<Vec<_>>();
            let next_offset = value["offset"]
                .as_str()
                .filter(|s| !s.is_empty() && *s != offset.as_str())
                .map(str::to_owned);
            let has_more = value["has_more"].as_bool().unwrap_or(next_offset.is_some());
            let next = if has_more {
                next_offset.map(|offset| Cursor {
                    offset: Some(offset),
                    ..Default::default()
                })
            } else {
                None
            };
            return Ok(Message::CursorPage {
                page,
                pn,
                list,
                title: "关注动态 · 视频".into(),
                next,
            });
        }
        4 => {
            if query.is_empty() {
                return Ok(Message::Page(vec![], "搜索 · s 输入关键词".into()));
            }
            let value = api
                .signed(
                    "/x/web-interface/wbi/search/type",
                    &[
                        (
                            "search_type",
                            if up {
                                "bili_user".into()
                            } else {
                                "video".into()
                            },
                        ),
                        ("keyword", query.clone()),
                        ("page", pn.to_string()),
                        ("page_size", "20".into()),
                    ],
                )
                .await?;
            let list = if up {
                value["result"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| Video {
                        mid: model::number(&v["mid"]),
                        title: model::clean(v["uname"].as_str().unwrap_or("")),
                        up: "UP 主 · Enter 投稿列表".into(),
                        cover: v["upic"].as_str().unwrap_or("").into(),
                        ..Default::default()
                    })
                    .collect()
            } else {
                model::videos(&value["result"])
            };
            (
                list,
                format!("搜索{} · {query}", if up { " UP 主" } else { "视频" }),
            )
        }
        5 => return Ok(Message::Folders(folders(api).await?, false, None)),
        6 => {
            let value = api.get("/x/v2/history/toview", &[]).await?;
            (model::videos(&value["list"]), "稍后再看".into())
        }
        7 => {
            let max = cursor.max.clone().unwrap_or_else(|| "0".into());
            let view_at = cursor.view_at.clone().unwrap_or_else(|| "0".into());
            let business = cursor.business.clone().unwrap_or_else(|| "archive".into());
            let value = api
                .get(
                    "/x/web-interface/history/cursor",
                    &[
                        ("ps", "20".into()),
                        ("type", "archive".into()),
                        ("max", max.clone()),
                        ("view_at", view_at.clone()),
                        ("business", business.clone()),
                    ],
                )
                .await?;
            let list = value["list"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|v| v["history"]["business"] == "archive")
                .map(|v| {
                    let mut video = Video::parse(v);
                    video.bvid = v["history"]["bvid"].as_str().unwrap_or("").into();
                    video.aid = model::number(&v["history"]["oid"]);
                    video.cid = model::number(&v["history"]["cid"]);
                    video.up = model::clean(v["author_name"].as_str().unwrap_or(""));
                    video.mid = model::number(&v["author_mid"]);
                    video
                })
                .collect::<Vec<_>>();
            let returned = &value["cursor"];
            let next_max = cursor_string(&returned["max"]);
            let next_view = cursor_string(&returned["view_at"]);
            let next_business = returned["business"].as_str().map(str::to_owned);
            let changed = next_max.as_deref().is_some_and(|v| v != max.as_str())
                || next_view.as_deref().is_some_and(|v| v != view_at.as_str());
            let has_more = value["has_more"]
                .as_bool()
                .unwrap_or(changed && !list.is_empty());
            let next = if has_more && changed {
                Some(Cursor {
                    max: next_max,
                    view_at: next_view,
                    business: next_business,
                    ..Default::default()
                })
            } else {
                None
            };
            return Ok(Message::CursorPage {
                page,
                pn,
                list,
                title: "历史记录".into(),
                next,
            });
        }
        _ => bail!("未知页面"),
    };
    Ok(Message::Page(videos, title))
}
fn demo_videos() -> Vec<Video> {
    [
    ("在终端里看 B 站：让专注多一点","终端工作室",382400,"12:08"),
    ("从零理解 Rust 的所有权与借用","代码漫游",216800,"24:36"),
    ("一个人的周末，在山野间慢慢走","山间来信",802100,"08:42"),
    ("用 Nix 搭建可以复现的开发环境","Linux 日常",126700,"18:27"),
    ("给生活留一点空白｜桌面与工作流","慢速频道",450600,"10:56"),
    ("夜晚的城市，和一首没有名字的歌","声音收藏家",1304200,"04:18"),
    ("这一次，我们把镜头交给星空","宇宙观测站",687200,"15:03"),
    ("十分钟，把 FFmpeg 的常用操作讲清楚","媒体实验室",96500,"10:00"),
    ("开源项目背后的日常：把小工具做好","开发者手记",184300,"16:48"),
    ("从一杯咖啡开始的清晨","日常收集",392800,"06:21"),
].into_iter().enumerate().map(|(i,(title,up,views,duration))|Video{bvid:format!("BV1demo{:05}",i),aid:1000+i as u64,cid:2000+i as u64,title:title.into(),up:up.into(),mid:42,cover:"demo".into(),views,danmaku:326,likes:14600,duration:duration.into(),description:"这里是离线展示数据。真实运行时会加载 B 站视频简介、分 P 与合集。\n\n终端负责浏览与选择，mpv 负责硬件解码和 ASS 弹幕。".into(),pages:vec![model::Part{cid:2000+i as u64,page:1,part:"正片".into()},model::Part{cid:3000+i as u64,page:2,part:"幕后花絮".into()}],collection:vec![]}).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Modifier};
    fn app() -> App {
        App::new(
            Api::new(String::new()).unwrap(),
            Config::default(),
            true,
            None,
        )
    }
    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
            .replace(' ', "")
    }
    #[test]
    fn local_filter_is_incremental_keeps_identity_and_escape_snapshot() {
        let mut app = app();
        app.selected = 3;
        app.key(key(KeyCode::Char('/'))).unwrap();
        app.key(key(KeyCode::Down)).unwrap();
        let selected = app.selected_key();
        app.paste("shenghuo");
        assert!(!app.filtered().is_empty() && app.filtered().len() < app.list.len());
        assert_eq!(app.selected_key(), selected);
        app.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL))
            .unwrap();
        assert_eq!(app.filter.as_str(), "shenghuo");
        app.key(key(KeyCode::Enter)).unwrap();
        app.key(key(KeyCode::Char('/'))).unwrap();
        app.paste("\nq\nmissing");
        assert!(app.filtered().is_empty());
        assert_eq!(app.selected, 0);
        app.key(key(KeyCode::Enter)).unwrap();
        let empty = screen(&mut app, 80, 24);
        assert!(empty.contains("0/10"));
        assert!(empty.contains("shenghuoqmissing"));
        assert!(empty.contains("Esc清除过滤"));
        app.key(key(KeyCode::Esc)).unwrap();
        assert!(app.filter.is_empty());
        app.key(key(KeyCode::Char('/'))).unwrap();
        app.paste("nix");
        app.key(key(KeyCode::Enter)).unwrap();
        app.key(key(KeyCode::Char('/'))).unwrap();
        app.paste("missing");
        app.key(key(KeyCode::Esc)).unwrap();
        assert_eq!(app.filter.as_str(), "nix");
        assert!(!app.filtered().is_empty());
        assert!(app.filtered().len() < app.list.len());
        app.paste("q");
        assert_eq!(app.filter.as_str(), "nix");
    }
    #[test]
    fn refresh_and_filtered_mouse_rows_keep_video_ids_and_highlight_han() {
        let mut app = app();
        app.set_list(vec![
            Video {
                bvid: "a".into(),
                title: "北京 Apple".into(),
                ..Default::default()
            },
            Video {
                bvid: "b".into(),
                title: "香港 Apple".into(),
                ..Default::default()
            },
        ]);
        app.selected = 1;
        app.filter.set("apple");
        let mut reversed = app.list.clone();
        reversed.reverse();
        app.apply_message(Message::Page(reversed, "样例".into()));
        assert_eq!(app.selected_key().as_deref(), Some("b"));
        app.key(key(KeyCode::Char('/'))).unwrap();
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL))
            .unwrap();
        app.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL))
            .unwrap();
        app.paste("xianggang");
        app.key(key(KeyCode::Enter)).unwrap();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(terminal
            .backend()
            .buffer()
            .content
            .iter()
            .any(|cell| cell.symbol() == "香" && cell.fg == YELLOW));
        let row = app.list_rect.y + 2;
        app.handle_event(Event::Mouse(event::MouseEvent {
            kind: MouseEventKind::Down(event::MouseButton::Left),
            column: 2,
            row,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
        assert_eq!(app.selected_key().as_deref(), Some("b"));
        let last = app.selected;
        app.handle_event(Event::Mouse(event::MouseEvent {
            kind: MouseEventKind::Down(event::MouseButton::Left),
            column: 2,
            row: app.list_rect.bottom() - 1,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
        assert_eq!(app.selected, last);
    }
    fn buffered(app: &mut App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        terminal.backend().buffer().clone()
    }

    #[test]
    fn filter_cache_expires_when_rows_or_progress_change() {
        let mut app = app();
        app.set_list(vec![
            Video {
                bvid: "a".into(),
                title: "北京 Apple".into(),
                ..Default::default()
            },
            Video {
                bvid: "b".into(),
                title: "香港 Nix".into(),
                ..Default::default()
            },
        ]);
        app.filter.set("apple");
        assert_eq!(app.filtered_len(), 1);
        assert_eq!(app.selected_key().as_deref(), Some("a"));
        // Replacing the list with the same number of rows must drop the cached
        // matches instead of showing the previous snapshot.
        app.set_list(vec![
            Video {
                bvid: "c".into(),
                title: "上海 Nix".into(),
                ..Default::default()
            },
            Video {
                bvid: "d".into(),
                title: "广州 Nix".into(),
                ..Default::default()
            },
        ]);
        assert_eq!(app.filtered_len(), 0);
        app.filter.set("nix");
        assert_eq!(app.filtered_len(), 2);
        // Progress states are matched text too; updating one expires the queue
        // cache for the download page.
        app.page = 8;
        app.push_queue_item(QueueItem {
            title: "下载项".into(),
            state: "下载中".into(),
            bytes: 0,
        });
        app.filter.set("失败");
        assert_eq!(app.filtered_queue_len(), 0);
        app.set_queue_progress(0, "失败：网络中断".into(), 0);
        assert_eq!(app.filtered_queue_len(), 1);
    }

    #[test]
    fn windowed_rows_match_a_full_draw_and_keep_absolute_offsets() {
        let mut app = app();
        app.set_list(
            (0..200)
                .map(|index| Video {
                    bvid: format!("BVwindow{index:05}"),
                    title: format!("第{index}个视频：窗口化渲染"),
                    up: format!("UP{index}"),
                    duration: "10:00".into(),
                    ..Default::default()
                })
                .collect(),
        );
        // The first draw has no row-window height yet and builds every row;
        // the redraw only builds the visible window and must be identical.
        let full = buffered(&mut app, 120, 30);
        let windowed = buffered(&mut app, 120, 30);
        assert_eq!(full.content, windowed.content);
        let text: String = windowed.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("200/200"));
        // Jump to the end: the window starts near the end, the selected row is
        // still visible, and the mouse offset stays absolute.
        app.key(key(KeyCode::End)).unwrap();
        let _ = buffered(&mut app, 120, 30);
        let scrolled = buffered(&mut app, 120, 30);
        let again = buffered(&mut app, 120, 30);
        assert_eq!(scrolled.content, again.content);
        let text: String = scrolled
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
            .replace(' ', "");
        assert!(text.contains("第199个视频"));
        assert!(!text.contains("第0个视频"));
        assert!(app.list_offset > 0 && app.list_offset < 200);
        let offset = app.list_offset;
        app.handle_event(Event::Mouse(event::MouseEvent {
            kind: MouseEventKind::Down(event::MouseButton::Left),
            column: 2,
            row: app.list_body.y,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
        assert_eq!(app.selected, offset);
    }

    #[test]
    fn remote_search_waits_for_enter_and_all_inputs_use_character_editing() {
        let mut app = app();
        app.key(key(KeyCode::Char('s'))).unwrap();
        app.paste("Apple 中文");
        assert!(app.query.is_empty());
        app.key(key(KeyCode::Home)).unwrap();
        app.key(key(KeyCode::Char('中'))).unwrap();
        app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT))
            .unwrap();
        app.key(key(KeyCode::Enter)).unwrap();
        assert_eq!(app.query, "中Apple 中文");
        assert_eq!(app.page, 4);
        assert!(app.modal.is_none());
        for (width, height) in [(80, 24), (120, 24), (1, 1)] {
            screen(&mut app, width, height);
            app.key(key(KeyCode::Char('s'))).unwrap();
            screen(&mut app, width, height);
            app.key(key(KeyCode::Esc)).unwrap();
        }
    }
    #[test]
    fn api_errors_remain_visible_with_a_red_title_and_retry_instruction() {
        let mut app = app();
        app.clear_list();
        app.apply_message(Message::Error(
            "请求参数不正确（错误码 -400）：接口原因".into(),
        ));
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        assert!(terminal
            .backend()
            .buffer()
            .content
            .iter()
            .any(|cell| cell.fg == RED));
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("请求失败") && text.contains("-400") && text.contains("接口原因"));
        app.key(key(KeyCode::Esc)).unwrap();
        let text = screen(&mut app, 80, 24);
        assert!(text.contains("加载失败") && text.contains("R重试"));
    }
    #[tokio::test]
    async fn losing_focus_cancels_passive_work_and_blocks_qr_polling() {
        let mut app = app();
        let generation = app.read_generation;
        app.read_job = Some(tokio::spawn(std::future::pending()));
        app.cover_job = Some(tokio::spawn(std::future::pending()));
        app.image_requested = "fixture".into();
        app.modal = Some(Modal::Qr {
            key: "0123456789abcdef0123456789abcdef".into(),
            art: String::new(),
            status: String::new(),
            last: std::time::Instant::now() - Duration::from_secs(10),
        });
        app.focus(false);
        app.poll_qr();
        assert!(!app.focused && app.read_job.is_none() && app.cover_job.is_none());
        assert!(!app.polling);
        assert!(app.image_requested.is_empty());
        assert!(!app.apply_message(Message::Read(
            generation,
            Box::new(Message::Page(vec![], "旧请求".into()))
        )));
        app.focus(true);
        assert!(app.focused && !app.polling);
    }
    #[tokio::test]
    async fn focus_resumes_completed_reads_before_their_results_are_consumed() {
        for qr in [false, true] {
            let mut app = app();
            app.demo = false;
            if qr {
                app.modal = Some(Modal::Qr {
                    key: String::new(),
                    art: String::new(),
                    status: "正在获取二维码".into(),
                    last: std::time::Instant::now(),
                });
            }
            app.request(async { Ok(Message::Page(vec![], "尚未消费".into())) });
            while !app.read_job.as_ref().unwrap().is_finished() {
                tokio::task::yield_now().await;
            }
            assert!(app.loading);
            app.focus(false);
            assert!(app.resume_read);
            assert!(!app.receive());
            assert_ne!(app.heading, "尚未消费");
            app.focus(true);
            assert!(app.loading && app.read_job.is_some());
            assert!(!app.resume_read);
            app.cancel_read();
        }
    }
    #[test]
    fn qr_modal_shows_complete_art_or_an_explicit_size_instruction() {
        let mut app = app();
        let art =
            qr_art("https://account.bilibili.com/h5/account-h5/auth/scan-web?fixture=1").unwrap();
        app.modal = Some(Modal::Qr {
            key: String::new(),
            art,
            status: "等待扫码".into(),
            last: std::time::Instant::now(),
        });
        assert!(screen(&mut app, 80, 24).contains("请放大终端"));
        assert!(screen(&mut app, 120, 50).contains('█'));
        screen(&mut app, 1, 1);
    }

    #[test]
    fn qr_uses_half_blocks() {
        let art = qr_art("https://example.com/fixture").unwrap();
        assert!(art.contains('▀'));
        assert!(art
            .lines()
            .all(|l| l.chars().count() == art.lines().next().unwrap().chars().count()));
    }
    #[test]
    fn cover_upload_is_cached_until_the_placement_changes() {
        let mut app = app();
        app.image = Some(CoverImage::new(
            "cover".into(),
            vec![0x89, b'P', b'N', b'G'],
        ));
        app.image_rect = Some(ratatui::layout::Rect::new(4, 2, 20, 6));
        let mut out = Vec::new();
        assert!(app.paint_cover_to(&mut out).unwrap());
        // Delete the previous placement, then position and upload the new one.
        assert!(out.windows(8).any(|window| window == b"\x1b7\x1b[3;5H"));
        assert!(out.windows(6).any(|window| window == b"\x1b_Ga=T"));
        let upload = out.len();
        // A dirty frame that keeps the same cover and rect must not write the
        // multi-hundred-kilobyte payload again.
        out.clear();
        assert!(!app.paint_cover_to(&mut out).unwrap());
        assert!(out.is_empty());
        // Moving or replacing the cover re-uploads it exactly once.
        app.image_rect = Some(ratatui::layout::Rect::new(6, 2, 20, 6));
        assert!(app.paint_cover_to(&mut out).unwrap());
        assert_eq!(out.len(), upload);
        out.clear();
        app.image = Some(CoverImage::new(
            "other".into(),
            vec![0x89, b'P', b'N', b'G'],
        ));
        assert!(app.paint_cover_to(&mut out).unwrap());
        assert!(out.windows(6).any(|window| window == b"\x1b_Ga=T"));
        // Hiding the cover (overlay open, narrow window) deletes the placement
        // once and stays quiet afterwards.
        out.clear();
        app.modal = Some(Modal::Help);
        app.image_rect = None;
        assert!(app.paint_cover_to(&mut out).unwrap());
        assert!(out.windows(4).any(|window| window == b"\x1b_Ga"));
        out.clear();
        assert!(!app.paint_cover_to(&mut out).unwrap());
        assert!(out.is_empty());
        // A fresh app with nothing painted sends nothing at all.
        let mut quiet = App::new(
            Api::new(String::new()).unwrap(),
            Config::default(),
            true,
            None,
        );
        quiet.modal = Some(Modal::Help);
        let mut out = Vec::new();
        assert!(!quiet.paint_cover_to(&mut out).unwrap());
        assert!(out.is_empty());
    }

    #[test]
    fn draw_uses_the_shared_shell_cards_and_selection_tokens() {
        let mut app = app();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        // Shell header: active tab number is blue and its label is underlined.
        let active = (0..120)
            .find(|x| buffer[(*x, 0)].symbol() == "推")
            .expect("active tab label");
        assert_eq!(buffer[(active.saturating_sub(2), 0)].fg, BLUE);
        assert!(buffer[(active, 0)].modifier.contains(Modifier::UNDERLINED));
        // Frameless sections: a single-panel page draws no focus outline at
        // all, and the selected row is carried by the blue marker plus bright
        // bold ink instead of a filled band.
        assert_eq!(
            buffer
                .content
                .iter()
                .filter(|cell| matches!(cell.symbol(), "╭" | "╮" | "╰" | "╯"))
                .count(),
            0
        );
        let first_row = (2..30)
            .find(|y| buffer[(2, *y)].symbol() == "▎")
            .expect("selected row marker");
        assert_eq!(buffer[(2, first_row)].fg, BLUE);
        assert_eq!(buffer[(2, first_row)].bg, Color::Reset);
        assert_eq!(buffer[(60, first_row)].bg, Color::Reset);
        // Footer hint keys use the blue token, then the muted description.
        let enter = (0..40)
            .find(|x| buffer[(*x, 29)].symbol() == "E")
            .expect("hint key");
        assert_eq!(buffer[(enter, 29)].fg, BLUE);
        assert_eq!(buffer[(enter + 5, 29)].fg, MUTED);
    }

    #[test]
    fn draw_hides_secondary_columns_below_100_columns() {
        let mut app = app();
        let wide = screen(&mut app, 120, 30);
        assert!(wide.contains("标题") && wide.contains("UP主") && wide.contains("时长"));
        let narrow = screen(&mut app, 90, 24);
        assert!(narrow.contains("标题") && narrow.contains("UP主"));
        assert!(!narrow.contains("时长"));
    }

    #[test]
    fn draw_shows_the_shared_too_small_hint_and_download_empty_state() {
        let mut app = app();
        let too_small = screen(&mut app, 60, 15);
        assert!(too_small.contains("终端窗口太小"));
        app.page = 8;
        let downloads = screen(&mut app, 120, 24);
        assert!(downloads.contains("下载队列"));
        assert!(downloads.contains("0/0"));
        assert!(downloads.contains("选择视频后v下载"));
    }

    #[test]
    fn fixture_detail_parser() {
        let v: Value = serde_json::from_str(include_str!("../fixtures/video.json")).unwrap();
        let video = Video::parse(&v["data"]);
        assert!(!video.bvid.is_empty());
    }
}
