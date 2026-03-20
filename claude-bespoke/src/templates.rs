use std::collections::HashMap;
use std::sync::OnceLock;
use serde::Serialize;
use tera::{Context, Tera};

use crate::{esc, pager_html, render_md, Board, BoardView, NotifView, PostView, ThreadRow, User};

const CSS: &str = include_str!("../static/style.css");
const JS: &str = include_str!("../static/app.js");

static TERA: OnceLock<Tera> = OnceLock::new();

fn tera() -> &'static Tera {
    TERA.get_or_init(|| {
        let glob = format!("{}/templates/**/*.html", env!("CARGO_MANIFEST_DIR"));
        let tera = Tera::new(&glob).expect("failed to load templates");
        tera
    })
}

fn avatar(username: &str, display_name: &str) -> String {
    let hash = username
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    let hue = hash % 360;
    let init: String = display_name
        .split_whitespace()
        .take(2)
        .filter_map(|w| w.chars().next())
        .collect::<String>()
        .to_uppercase();
    let init = if init.is_empty() {
        username
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string()
    } else {
        init
    };
    format!("data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='80'%20height='80'%3E%3Crect%20width='80'%20height='80'%20rx='8'%20fill='hsl({},50%25,45%25)'/%3E%3Ctext%20x='40'%20y='52'%20text-anchor='middle'%20fill='white'%20font-size='28'%20font-family='sans-serif'%20font-weight='bold'%3E{}%3C/text%3E%3C/svg%3E", hue, init)
}

fn base_context(title: &str, user: Option<&User>, unread: i64, crumbs_html: &str, flash: Option<&str>) -> Context {
    let mut ctx = Context::new();
    ctx.insert("title", title);
    ctx.insert("user", &user);
    ctx.insert("unread", &unread);
    ctx.insert("css", CSS);
    ctx.insert("js", JS);
    if !crumbs_html.is_empty() {
        ctx.insert("crumbs_html", crumbs_html);
    }
    if let Some(f) = flash {
        ctx.insert("flash", f);
    }
    ctx
}

fn render(template: &str, ctx: &Context) -> String {
    tera().render(template, ctx).expect("template render failed")
}

// ── Category wrapper for index ──────────────────────────────────────────

#[derive(Serialize)]
struct CatGroup {
    name: String,
    boards: Vec<BoardView>,
}

// ── Post view for thread template ───────────────────────────────────────

#[derive(Serialize)]
struct PostViewTpl {
    id: i64,
    thread_id: i64,
    content_html: String,
    created_at: String,
    user_id: i64,
    username: String,
    display_name: String,
    role: String,
    badges: Vec<String>,
    avatar: String,
    post_count: i64,
    joined: String,
    num: i64,
}

// ── Perm row for board edit template ────────────────────────────────────

#[derive(Serialize)]
struct PermRow {
    role: String,
    can_read: bool,
    can_post: bool,
    can_comment: bool,
}

// ── Render functions ────────────────────────────────────────────────────

pub fn render_index(
    cats: &[(String, Vec<BoardView>)],
    user: Option<&User>,
    unread: i64,
    flash: Option<&str>,
) -> String {
    let mut ctx = base_context("Home", user, unread, "<a href=\"/\">Forum</a>", flash);
    let groups: Vec<CatGroup> = cats
        .iter()
        .map(|(name, boards)| CatGroup {
            name: name.clone(),
            boards: boards.clone(),
        })
        .collect();
    ctx.insert("cats", &groups);
    render("index.html", &ctx)
}

pub fn render_board(
    board: &Board,
    threads: &[ThreadRow],
    can_post: bool,
    pg: i64,
    pages: i64,
    user: Option<&User>,
    unread: i64,
    flash: Option<&str>,
) -> String {
    let crumbs = format!(
        "<a href=\"/\">Forum</a> / <a href=\"/b/{}\">{}</a>",
        esc(&board.slug),
        esc(&board.name)
    );
    let mut ctx = base_context(&board.name, user, unread, &crumbs, flash);
    ctx.insert("board", board);
    ctx.insert("threads", threads);
    ctx.insert("can_post", &can_post);
    ctx.insert("pager_html", &pager_html(pg, pages, &format!("/b/{}", board.slug)));
    render("board.html", &ctx)
}

pub fn render_thread(
    thread: &ThreadRow,
    board: &Board,
    posts: &[PostView],
    can_comment: bool,
    modp: bool,
    pg: i64,
    pages: i64,
    user: Option<&User>,
    unread: i64,
) -> String {
    let crumbs = format!(
        "<a href=\"/\">Forum</a> / <a href=\"/b/{}\">{}</a> / {}",
        esc(&board.slug),
        esc(&board.name),
        esc(&thread.title)
    );
    let mut ctx = base_context(&thread.title, user, unread, &crumbs, None);
    ctx.insert("thread", thread);
    ctx.insert("can_comment", &can_comment);
    ctx.insert("modp", &modp);
    ctx.insert("pager_html", &pager_html(pg, pages, &format!("/t/{}", thread.id)));

    let offset = (pg - 1) * 25;
    let tpl_posts: Vec<PostViewTpl> = posts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let av = if p.avatar_url.is_empty() {
                avatar(&p.username, &p.display_name)
            } else {
                p.avatar_url.clone()
            };
            PostViewTpl {
                id: p.id,
                thread_id: p.thread_id,
                content_html: p.content_html.clone(),
                created_at: p.created_at.clone(),
                user_id: p.user_id,
                username: p.username.clone(),
                display_name: p.display_name.clone(),
                role: p.role.clone(),
                badges: p.badges.clone(),
                avatar: av,
                post_count: p.post_count,
                joined: p.joined.clone(),
                num: offset + i as i64 + 1,
            }
        })
        .collect();
    ctx.insert("posts", &tpl_posts);
    render("thread.html", &ctx)
}

pub fn render_login(error: Option<&str>) -> String {
    let mut ctx = base_context("Login", None, 0, "", None);
    if let Some(e) = error {
        ctx.insert("error", e);
    }
    render("login.html", &ctx)
}

pub fn render_register(error: Option<&str>) -> String {
    let mut ctx = base_context("Register", None, 0, "", None);
    if let Some(e) = error {
        ctx.insert("error", e);
    }
    render("register.html", &ctx)
}

pub fn render_new_thread(
    board: &Board,
    user: Option<&User>,
    unread: i64,
    error: Option<&str>,
) -> String {
    let crumbs = format!(
        "<a href=\"/\">Forum</a> » <a href=\"/b/{}\">{}</a> » New",
        esc(&board.slug),
        esc(&board.name)
    );
    let mut ctx = base_context("New Topic", user, unread, &crumbs, None);
    ctx.insert("board", board);
    if let Some(e) = error {
        ctx.insert("error", e);
    }
    render("new_thread.html", &ctx)
}

pub fn render_profile(
    profile: &User,
    recent: &[PostView],
    user: Option<&User>,
    unread: i64,
) -> String {
    let crumbs = format!("<a href=\"/\">Forum</a> / {}", esc(&profile.display_name));
    let mut ctx = base_context(&profile.display_name, user, unread, &crumbs, None);
    ctx.insert("profile", profile);
    ctx.insert("recent", recent);
    let bio_html = render_md(&profile.bio);
    if !bio_html.is_empty() {
        ctx.insert("bio_html", &bio_html);
    }
    let links: Vec<&str> = profile.links.lines().filter(|l| !l.trim().is_empty()).collect();
    ctx.insert("links", &links);
    let avatar_url = if profile.avatar_url.is_empty() {
        avatar(&profile.username, &profile.display_name)
    } else {
        profile.avatar_url.clone()
    };
    ctx.insert("avatar_url", &avatar_url);
    render("profile.html", &ctx)
}

pub fn render_settings(
    user: &User,
    unread: i64,
    error: Option<&str>,
    success: Option<&str>,
) -> String {
    let mut ctx = base_context("Settings", Some(user), unread, "<a href=\"/\">Forum</a> » Settings", None);
    if let Some(e) = error {
        ctx.insert("error", e);
    }
    if let Some(s) = success {
        ctx.insert("success", s);
    }
    render("settings.html", &ctx)
}

pub fn render_notifications(
    notifs: &[NotifView],
    pg: i64,
    pages: i64,
    user: &User,
    unread: i64,
) -> String {
    let mut ctx = base_context("Notifications", Some(user), unread, "<a href=\"/\">Forum</a> » Notifs", None);
    ctx.insert("notifs", notifs);
    ctx.insert("pager_html", &pager_html(pg, pages, "/notifications"));
    render("notifications.html", &ctx)
}

pub fn render_admin_boards(
    boards: &[Board],
    user: &User,
    unread: i64,
    flash: Option<&str>,
) -> String {
    let mut ctx = base_context("Admin: Boards", Some(user), unread, "<a href=\"/\">Forum</a> » Admin", flash);
    ctx.insert("boards", boards);
    render("admin/boards.html", &ctx)
}

pub fn render_admin_board_edit(
    board: &Board,
    perms: &HashMap<String, (bool, bool, bool)>,
    user: &User,
    unread: i64,
) -> String {
    let crumbs = format!(
        "<a href=\"/\">Forum</a> » <a href=\"/admin/boards\">Admin</a> » {}",
        esc(&board.name)
    );
    let mut ctx = base_context(&board.name, Some(user), unread, &crumbs, None);
    ctx.insert("board", board);
    let perm_rows: Vec<PermRow> = ["guest", "member", "moderator"]
        .iter()
        .map(|role| {
            let (cr, cp, cc) = perms.get(*role).copied().unwrap_or((
                *role != "guest",
                *role != "guest",
                *role != "guest",
            ));
            PermRow {
                role: role.to_string(),
                can_read: cr,
                can_post: cp,
                can_comment: cc,
            }
        })
        .collect();
    ctx.insert("perms", &perm_rows);
    render("admin/board_edit.html", &ctx)
}

pub fn render_admin_users(
    users: &[User],
    pg: i64,
    pages: i64,
    total: i64,
    user: &User,
    unread: i64,
) -> String {
    let mut ctx = base_context("Admin: Users", Some(user), unread, "<a href=\"/\">Forum</a> » Admin", None);
    ctx.insert("users", users);
    ctx.insert("total", &total);
    ctx.insert("pager_html", &pager_html(pg, pages, "/admin/users"));
    render("admin/users.html", &ctx)
}

pub fn render_admin_user_edit(
    target: &User,
    user: &User,
    unread: i64,
    flash: Option<&str>,
) -> String {
    let crumbs = format!(
        "<a href=\"/\">Forum</a> » <a href=\"/admin/users\">Admin</a> » {}",
        esc(&target.username)
    );
    let mut ctx = base_context(&target.username, Some(user), unread, &crumbs, flash);
    ctx.insert("target", target);
    let badge_str = target.badges.join(", ");
    ctx.insert("badge_str", &badge_str);
    render("admin/user_edit.html", &ctx)
}

pub fn render_error(code: u16, msg: &str, user: Option<&User>, unread: i64) -> String {
    let mut ctx = base_context(&code.to_string(), user, unread, "", None);
    ctx.insert("code", &code);
    ctx.insert("message", msg);
    render("error.html", &ctx)
}
