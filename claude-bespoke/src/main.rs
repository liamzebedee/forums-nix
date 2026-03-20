mod templates;

use std::collections::HashMap;
use std::io::Read;
use pulldown_cmark::{Event, Options, Parser};
use rouille::{router, Request, Response};
use rusqlite::{params, Connection};
use serde::Serialize;

// ── Data Types ──────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub email: String,
    pub password_hash: String,
    pub bio: String,
    pub avatar_url: String,
    pub links: String,
    pub role: String,
    pub badges: Vec<String>,
    pub post_count: i64,
    pub created_at: String,
    pub last_seen: String,
}

#[derive(Serialize)]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub category: String,
    pub position: i64,
}

#[derive(Serialize, Clone)]
pub struct BoardView {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub category: String,
    pub thread_count: i64,
    pub post_count: i64,
    pub last_post_at: Option<String>,
    pub last_user: Option<String>,
    pub last_display: Option<String>,
}

#[derive(Serialize)]
pub struct ThreadRow {
    pub id: i64,
    pub board_id: i64,
    pub title: String,
    pub pinned: bool,
    pub locked: bool,
    pub reply_count: i64,
    pub created_at: String,
    pub username: String,
    pub display_name: String,
    pub last_post_at: String,
    pub last_user: String,
    pub last_display: String,
}

#[derive(Serialize)]
pub struct PostView {
    pub id: i64,
    pub thread_id: i64,
    pub content_html: String,
    pub created_at: String,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub badges: Vec<String>,
    pub avatar_url: String,
    pub post_count: i64,
    pub joined: String,
    pub thread_title: String,
    pub board_slug: String,
    pub board_name: String,
}

#[derive(Serialize)]
pub struct NotifView {
    pub _id: i64,
    pub thread_id: i64,
    pub post_id: i64,
    pub read: bool,
    pub created_at: String,
    pub from_username: String,
    pub from_display: String,
    pub thread_title: String,
}

// ── Database ────────────────────────────────────────────────────────────

fn open_db(path: &str) -> Connection {
    let conn = Connection::open(path).expect("failed to open database");
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA cache_size=-64000;
         PRAGMA busy_timeout=5000;
         PRAGMA mmap_size=268435456;
         PRAGMA temp_store=MEMORY;
         PRAGMA foreign_keys=ON;",
    )
    .unwrap();
    conn
}

fn init_db(conn: &Connection) {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT UNIQUE NOT NULL COLLATE NOCASE,
            display_name TEXT NOT NULL,
            email TEXT NOT NULL COLLATE NOCASE,
            password_hash TEXT NOT NULL,
            bio TEXT DEFAULT '',
            avatar_url TEXT DEFAULT '',
            links TEXT DEFAULT '',
            role TEXT DEFAULT 'member',
            badges TEXT DEFAULT '[]',
            post_count INTEGER DEFAULT 0,
            created_at TEXT DEFAULT (datetime('now')),
            last_seen TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS sessions (
            token TEXT PRIMARY KEY,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS boards (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            slug TEXT UNIQUE NOT NULL,
            description TEXT DEFAULT '',
            category TEXT DEFAULT 'General',
            position INTEGER DEFAULT 0,
            created_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS board_permissions (
            board_id INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
            role TEXT NOT NULL,
            can_read INTEGER DEFAULT 1,
            can_post INTEGER DEFAULT 1,
            can_comment INTEGER DEFAULT 1,
            PRIMARY KEY (board_id, role)
        );
        CREATE TABLE IF NOT EXISTS threads (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            board_id INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
            user_id INTEGER NOT NULL REFERENCES users(id),
            title TEXT NOT NULL,
            pinned INTEGER DEFAULT 0,
            locked INTEGER DEFAULT 0,
            reply_count INTEGER DEFAULT 0,
            last_post_at TEXT DEFAULT (datetime('now')),
            last_post_user_id INTEGER,
            created_at TEXT DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS posts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            thread_id INTEGER NOT NULL REFERENCES threads(id) ON DELETE CASCADE,
            user_id INTEGER NOT NULL REFERENCES users(id),
            content TEXT NOT NULL,
            created_at TEXT DEFAULT (datetime('now')),
            updated_at TEXT
        );
        CREATE TABLE IF NOT EXISTS notifications (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            from_user_id INTEGER REFERENCES users(id),
            thread_id INTEGER REFERENCES threads(id) ON DELETE CASCADE,
            post_id INTEGER REFERENCES posts(id) ON DELETE CASCADE,
            type TEXT NOT NULL DEFAULT 'reply',
            read INTEGER DEFAULT 0,
            created_at TEXT DEFAULT (datetime('now'))
        );
        CREATE INDEX IF NOT EXISTS idx_threads_board ON threads(board_id, pinned DESC, last_post_at DESC);
        CREATE INDEX IF NOT EXISTS idx_posts_thread ON posts(thread_id, created_at);
        CREATE INDEX IF NOT EXISTS idx_notif_user ON notifications(user_id, read, created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions(user_id);",
    )
    .unwrap();

    let count: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap();
    if count == 0 {
        let hash = bcrypt::hash("admin", 10).unwrap();
        conn.execute(
            "INSERT INTO users (username, display_name, email, password_hash, role, badges) VALUES ('admin', 'Administrator', 'admin@forum.local', ?1, 'admin', '[\"Founder\"]')",
            params![hash],
        ).unwrap();
        conn.execute("INSERT INTO boards (name, slug, description, category, position) VALUES ('General Discussion', 'general', 'Talk about anything', 'General', 0)", []).unwrap();
        let board_id: i64 = conn.last_insert_rowid();
        for role in &["guest", "member", "moderator"] {
            let can_post = if *role == "guest" { 0 } else { 1 };
            conn.execute("INSERT INTO board_permissions (board_id, role, can_read, can_post, can_comment) VALUES (?1, ?2, 1, ?3, ?3)", params![board_id, role, can_post]).unwrap();
        }
        eprintln!("Seeded admin user (admin/admin) and default board.");
    }
}

const PER_PAGE: i64 = 25;

fn row_to_user(row: &rusqlite::Row) -> rusqlite::Result<User> {
    let badges_json: String = row.get("badges")?;
    let badges: Vec<String> = serde_json::from_str(&badges_json).unwrap_or_default();
    Ok(User {
        id: row.get("id")?,
        username: row.get("username")?,
        display_name: row.get("display_name")?,
        email: row.get("email")?,
        password_hash: row.get("password_hash")?,
        bio: row.get("bio")?,
        avatar_url: row.get("avatar_url")?,
        links: row.get("links")?,
        role: row.get("role")?,
        badges,
        post_count: row.get("post_count")?,
        created_at: row.get("created_at")?,
        last_seen: row.get("last_seen")?,
    })
}

fn get_user_by_id(conn: &Connection, id: i64) -> Option<User> {
    conn.query_row("SELECT * FROM users WHERE id = ?1", params![id], row_to_user).ok()
}

fn get_user_by_username(conn: &Connection, username: &str) -> Option<User> {
    conn.query_row("SELECT * FROM users WHERE username = ?1", params![username], row_to_user).ok()
}

fn get_user_by_session(conn: &Connection, token: &str) -> Option<User> {
    let user_id: i64 = conn.query_row("SELECT user_id FROM sessions WHERE token = ?1", params![token], |r| r.get(0)).ok()?;
    get_user_by_id(conn, user_id)
}

fn create_session(conn: &Connection, user_id: i64) -> String {
    use rand::Rng;
    let token: String = (0..32).map(|_| format!("{:02x}", rand::thread_rng().gen::<u8>())).collect();
    conn.execute("INSERT INTO sessions (token, user_id) VALUES (?1, ?2)", params![token, user_id]).unwrap();
    token
}

fn delete_session(conn: &Connection, token: &str) {
    conn.execute("DELETE FROM sessions WHERE token = ?1", params![token]).ok();
}

fn register_user(conn: &Connection, username: &str, display_name: &str, email: &str, password: &str) -> Result<i64, String> {
    let hash = bcrypt::hash(password, 10).map_err(|e| e.to_string())?;
    conn.execute("INSERT INTO users (username, display_name, email, password_hash) VALUES (?1,?2,?3,?4)", params![username, display_name, email, hash])
        .map_err(|e| if e.to_string().contains("UNIQUE") { "Already taken".to_string() } else { e.to_string() })?;
    Ok(conn.last_insert_rowid())
}

fn check_perm(conn: &Connection, board_id: i64, role: &str, perm: &str) -> bool {
    if role == "admin" { return true; }
    let col = match perm {
        "can_read" => "can_read",
        "can_post" => "can_post",
        "can_comment" => "can_comment",
        _ => return false,
    };
    let sql = format!("SELECT {} FROM board_permissions WHERE board_id = ?1 AND role = ?2", col);
    conn.query_row(&sql, params![board_id, role], |r| r.get::<_, bool>(0)).unwrap_or(perm == "can_read")
}

fn list_boards(conn: &Connection, user: Option<&User>) -> Vec<(String, Vec<BoardView>)> {
    let role = user.map(|u| u.role.as_str()).unwrap_or("guest");
    let mut stmt = conn.prepare("SELECT b.id, b.name, b.slug, b.description, b.category, (SELECT COUNT(*) FROM threads WHERE board_id = b.id) as thread_count, COALESCE((SELECT SUM(reply_count + 1) FROM threads WHERE board_id = b.id), 0) as post_count, lt.last_post_at, lu.username as last_user, lu.display_name as last_display FROM boards b LEFT JOIN threads lt ON lt.id = (SELECT t2.id FROM threads t2 WHERE t2.board_id = b.id ORDER BY t2.last_post_at DESC LIMIT 1) LEFT JOIN users lu ON lu.id = lt.last_post_user_id ORDER BY b.category, b.position").unwrap();
    let boards: Vec<BoardView> = stmt.query_map([], |r| {
        Ok(BoardView {
            id: r.get(0)?,
            name: r.get(1)?,
            slug: r.get(2)?,
            description: r.get(3)?,
            category: r.get(4)?,
            thread_count: r.get(5)?,
            post_count: r.get(6)?,
            last_post_at: r.get(7)?,
            last_user: r.get(8)?,
            last_display: r.get(9)?,
        })
    }).unwrap().filter_map(|r| r.ok()).collect();
    let mut cats: Vec<(String, Vec<BoardView>)> = Vec::new();
    for b in boards {
        if !check_perm(conn, b.id, role, "can_read") { continue; }
        let cat = b.category.clone();
        if let Some(entry) = cats.iter_mut().find(|(c, _)| c == &cat) {
            entry.1.push(b);
        } else {
            cats.push((cat, vec![b]));
        }
    }
    cats
}

fn get_board(conn: &Connection, slug: &str) -> Option<Board> {
    conn.query_row("SELECT id, name, slug, description, category, position FROM boards WHERE slug = ?1", params![slug], |r| {
        Ok(Board {
            id: r.get(0)?,
            name: r.get(1)?,
            slug: r.get(2)?,
            description: r.get(3)?,
            category: r.get(4)?,
            position: r.get(5)?,
        })
    }).ok()
}

fn get_board_by_id(conn: &Connection, id: i64) -> Option<Board> {
    conn.query_row("SELECT id, name, slug, description, category, position FROM boards WHERE id = ?1", params![id], |r| {
        Ok(Board {
            id: r.get(0)?,
            name: r.get(1)?,
            slug: r.get(2)?,
            description: r.get(3)?,
            category: r.get(4)?,
            position: r.get(5)?,
        })
    }).ok()
}

fn list_threads(conn: &Connection, board_id: i64, page: i64) -> (Vec<ThreadRow>, i64) {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM threads WHERE board_id = ?1", params![board_id], |r| r.get(0)).unwrap_or(0);
    let pages = (total + PER_PAGE - 1) / PER_PAGE;
    let offset = (page - 1) * PER_PAGE;
    let mut stmt = conn.prepare("SELECT t.id, t.board_id, t.title, t.pinned, t.locked, t.reply_count, t.created_at, u.username, u.display_name, t.last_post_at, COALESCE(lu.username,'') as last_user, COALESCE(lu.display_name,'') as last_display FROM threads t JOIN users u ON u.id = t.user_id LEFT JOIN users lu ON lu.id = t.last_post_user_id WHERE t.board_id = ?1 ORDER BY t.pinned DESC, t.last_post_at DESC LIMIT ?2 OFFSET ?3").unwrap();
    let rows = stmt.query_map(params![board_id, PER_PAGE, offset], |r| {
        Ok(ThreadRow {
            id: r.get(0)?,
            board_id: r.get(1)?,
            title: r.get(2)?,
            pinned: r.get::<_, i64>(3)? != 0,
            locked: r.get::<_, i64>(4)? != 0,
            reply_count: r.get(5)?,
            created_at: r.get(6)?,
            username: r.get(7)?,
            display_name: r.get(8)?,
            last_post_at: r.get(9)?,
            last_user: r.get(10)?,
            last_display: r.get(11)?,
        })
    }).unwrap().filter_map(|r| r.ok()).collect();
    (rows, pages)
}

fn get_thread(conn: &Connection, id: i64) -> Option<ThreadRow> {
    conn.query_row("SELECT t.id, t.board_id, t.title, t.pinned, t.locked, t.reply_count, t.created_at, u.username, u.display_name, t.last_post_at, '', '' FROM threads t JOIN users u ON u.id = t.user_id WHERE t.id = ?1", params![id], |r| {
        Ok(ThreadRow {
            id: r.get(0)?,
            board_id: r.get(1)?,
            title: r.get(2)?,
            pinned: r.get::<_, i64>(3)? != 0,
            locked: r.get::<_, i64>(4)? != 0,
            reply_count: r.get(5)?,
            created_at: r.get(6)?,
            username: r.get(7)?,
            display_name: r.get(8)?,
            last_post_at: r.get(9)?,
            last_user: String::new(),
            last_display: String::new(),
        })
    }).ok()
}

fn list_posts(conn: &Connection, thread_id: i64, page: i64) -> (Vec<PostView>, i64) {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM posts WHERE thread_id = ?1", params![thread_id], |r| r.get(0)).unwrap_or(0);
    let pages = (total + PER_PAGE - 1) / PER_PAGE;
    let offset = (page - 1) * PER_PAGE;
    let mut stmt = conn.prepare("SELECT p.id, p.thread_id, p.content, p.created_at, u.id, u.username, u.display_name, u.role, u.badges, u.avatar_url, u.post_count, u.created_at FROM posts p JOIN users u ON u.id = p.user_id WHERE p.thread_id = ?1 ORDER BY p.created_at ASC LIMIT ?2 OFFSET ?3").unwrap();
    let rows = stmt.query_map(params![thread_id, PER_PAGE, offset], |r| {
        let content: String = r.get(2)?;
        let badges_json: String = r.get(8)?;
        let badges: Vec<String> = serde_json::from_str(&badges_json).unwrap_or_default();
        Ok(PostView {
            id: r.get(0)?,
            thread_id: r.get(1)?,
            content_html: render_md(&content),
            created_at: r.get(3)?,
            user_id: r.get(4)?,
            username: r.get(5)?,
            display_name: r.get(6)?,
            role: r.get(7)?,
            badges,
            avatar_url: r.get(9)?,
            post_count: r.get(10)?,
            joined: r.get(11)?,
            thread_title: String::new(),
            board_slug: String::new(),
            board_name: String::new(),
        })
    }).unwrap().filter_map(|r| r.ok()).collect();
    (rows, pages)
}

fn create_thread_and_post(conn: &Connection, board_id: i64, user_id: i64, title: &str, content: &str) -> i64 {
    conn.execute("INSERT INTO threads (board_id, user_id, title, last_post_user_id) VALUES (?1,?2,?3,?2)", params![board_id, user_id, title]).unwrap();
    let thread_id = conn.last_insert_rowid();
    conn.execute("INSERT INTO posts (thread_id, user_id, content) VALUES (?1,?2,?3)", params![thread_id, user_id, content]).unwrap();
    conn.execute("UPDATE users SET post_count = post_count + 1 WHERE id = ?1", params![user_id]).unwrap();
    thread_id
}

fn create_reply(conn: &Connection, thread_id: i64, user_id: i64, content: &str) -> i64 {
    conn.execute("INSERT INTO posts (thread_id, user_id, content) VALUES (?1,?2,?3)", params![thread_id, user_id, content]).unwrap();
    let post_id = conn.last_insert_rowid();
    conn.execute("UPDATE threads SET reply_count = reply_count + 1, last_post_at = datetime('now'), last_post_user_id = ?2 WHERE id = ?1", params![thread_id, user_id]).unwrap();
    conn.execute("UPDATE users SET post_count = post_count + 1 WHERE id = ?1", params![user_id]).unwrap();
    let mut stmt = conn.prepare("SELECT DISTINCT user_id FROM posts WHERE thread_id = ?1 AND user_id != ?2 UNION SELECT user_id FROM threads WHERE id = ?1 AND user_id != ?2").unwrap();
    let uids: Vec<i64> = stmt.query_map(params![thread_id, user_id], |r| r.get(0)).unwrap().filter_map(|r| r.ok()).collect();
    for uid in uids {
        let existing: i64 = conn.query_row("SELECT COUNT(*) FROM notifications WHERE user_id=?1 AND thread_id=?2 AND read=0", params![uid, thread_id], |r| r.get(0)).unwrap_or(0);
        if existing == 0 {
            conn.execute("INSERT INTO notifications (user_id, from_user_id, thread_id, post_id, type) VALUES (?1,?2,?3,?4,'reply')", params![uid, user_id, thread_id, post_id]).ok();
        }
    }
    post_id
}

fn count_unread(conn: &Connection, user_id: i64) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM notifications WHERE user_id = ?1 AND read = 0", params![user_id], |r| r.get(0)).unwrap_or(0)
}

fn list_notifications(conn: &Connection, user_id: i64, page: i64) -> (Vec<NotifView>, i64) {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM notifications WHERE user_id = ?1", params![user_id], |r| r.get(0)).unwrap_or(0);
    let pages = (total + PER_PAGE - 1) / PER_PAGE;
    let offset = (page - 1) * PER_PAGE;
    let mut stmt = conn.prepare("SELECT n.id, n.thread_id, n.post_id, n.read, n.created_at, u.username, u.display_name, t.title FROM notifications n JOIN users u ON u.id = n.from_user_id JOIN threads t ON t.id = n.thread_id WHERE n.user_id = ?1 ORDER BY n.created_at DESC LIMIT ?2 OFFSET ?3").unwrap();
    let rows = stmt.query_map(params![user_id, PER_PAGE, offset], |r| {
        Ok(NotifView {
            _id: r.get(0)?,
            thread_id: r.get(1)?,
            post_id: r.get(2)?,
            read: r.get::<_, i64>(3)? != 0,
            created_at: r.get(4)?,
            from_username: r.get(5)?,
            from_display: r.get(6)?,
            thread_title: r.get(7)?,
        })
    }).unwrap().filter_map(|r| r.ok()).collect();
    (rows, pages)
}

fn user_recent_posts(conn: &Connection, user_id: i64) -> Vec<PostView> {
    let mut stmt = conn.prepare("SELECT p.id, p.thread_id, p.content, p.created_at, u.id, u.username, u.display_name, u.role, u.badges, u.avatar_url, u.post_count, u.created_at, t.title, b.slug, b.name FROM posts p JOIN users u ON u.id = p.user_id JOIN threads t ON t.id = p.thread_id JOIN boards b ON b.id = t.board_id WHERE p.user_id = ?1 ORDER BY p.created_at DESC LIMIT 20").unwrap();
    stmt.query_map(params![user_id], |r| {
        let content: String = r.get(2)?;
        let badges_json: String = r.get(8)?;
        Ok(PostView {
            id: r.get(0)?,
            thread_id: r.get(1)?,
            content_html: render_md(&content),
            created_at: r.get(3)?,
            user_id: r.get(4)?,
            username: r.get(5)?,
            display_name: r.get(6)?,
            role: r.get(7)?,
            badges: serde_json::from_str(&badges_json).unwrap_or_default(),
            avatar_url: r.get(9)?,
            post_count: r.get(10)?,
            joined: r.get(11)?,
            thread_title: r.get(12)?,
            board_slug: r.get(13)?,
            board_name: r.get(14)?,
        })
    }).unwrap().filter_map(|r| r.ok()).collect()
}

fn list_all_boards(conn: &Connection) -> Vec<Board> {
    let mut stmt = conn.prepare("SELECT id, name, slug, description, category, position FROM boards ORDER BY category, position").unwrap();
    stmt.query_map([], |r| {
        Ok(Board {
            id: r.get(0)?,
            name: r.get(1)?,
            slug: r.get(2)?,
            description: r.get(3)?,
            category: r.get(4)?,
            position: r.get(5)?,
        })
    }).unwrap().filter_map(|r| r.ok()).collect()
}

fn get_board_perms(conn: &Connection, board_id: i64) -> HashMap<String, (bool, bool, bool)> {
    let mut stmt = conn.prepare("SELECT role, can_read, can_post, can_comment FROM board_permissions WHERE board_id = ?1").unwrap();
    let mut map = HashMap::new();
    for row in stmt.query_map(params![board_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get::<_, bool>(2)?, r.get::<_, bool>(3)?))
    }).unwrap().filter_map(|r| r.ok()) {
        map.insert(row.0, (row.1, row.2, row.3));
    }
    map
}

fn list_users_admin(conn: &Connection, page: i64) -> (Vec<User>, i64) {
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap_or(0);
    let pages = (total + PER_PAGE - 1) / PER_PAGE;
    let offset = (page - 1) * PER_PAGE;
    let mut stmt = conn.prepare("SELECT * FROM users ORDER BY id LIMIT ?1 OFFSET ?2").unwrap();
    let rows = stmt.query_map(params![PER_PAGE, offset], row_to_user).unwrap().filter_map(|r| r.ok()).collect();
    (rows, pages)
}

// ── Helpers ──────────────────────────────────────────────────────────────

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn render_md(text: &str) -> String {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let parser = Parser::new_ext(text, opts);
    let filtered = parser.filter(|ev| !matches!(ev, Event::Html(_) | Event::InlineHtml(_)));
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, filtered);
    html
}

pub fn pager_html(current: i64, total: i64, base_url: &str) -> String {
    if total <= 1 { return String::new(); }
    let mut h = String::from("<div class=\"pager\">");
    let sep = if base_url.contains('?') { '&' } else { '?' };
    for p in 1..=total {
        if p == current {
            h.push_str(&format!("<span class=\"cur\">{}</span>", p));
        } else {
            h.push_str(&format!("<a href=\"{}{}page={}\">{}</a>", base_url, sep, p, p));
        }
    }
    h.push_str("</div>");
    h
}

fn get_cookie(req: &Request, name: &str) -> Option<String> {
    let header = req.header("Cookie")?;
    for part in header.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name { return Some(v.trim().to_string()); }
        }
    }
    None
}

fn parse_form(req: &Request) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(mut data) = req.data() {
        let mut body = String::new();
        data.read_to_string(&mut body).ok();
        for (k, v) in form_urlencoded::parse(body.as_bytes()) {
            map.insert(k.into_owned(), v.into_owned());
        }
    }
    map
}

fn set_cookie(resp: Response, name: &str, value: &str, max_age: i64) -> Response {
    resp.with_additional_header("Set-Cookie", format!("{}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", name, value, max_age))
}

fn redirect(url: &str) -> Response {
    Response::redirect_303(url.to_string())
}

fn role_of(user: Option<&User>) -> &str {
    user.map(|u| u.role.as_str()).unwrap_or("guest")
}

fn is_mod(user: Option<&User>) -> bool {
    matches!(role_of(user), "admin" | "moderator")
}

// ── Request Handling ────────────────────────────────────────────────────────

fn handle(req: &Request, db_path: &str) -> Response {
    let conn = open_db(db_path);
    let session_token = get_cookie(req, "session");
    let user = session_token.as_deref().and_then(|t| get_user_by_session(&conn, t));
    let unread = user.as_ref().map(|u| count_unread(&conn, u.id)).unwrap_or(0);
    let flash = req.get_param("flash");
    if let Some(ref u) = user {
        conn.execute("UPDATE users SET last_seen = datetime('now') WHERE id = ?1", params![u.id]).ok();
    }
    router!(req,
        (GET) (/) => {
            let cats = list_boards(&conn, user.as_ref());
            Response::html(templates::render_index(&cats, user.as_ref(), unread, flash.as_deref()))
        },
        (GET) (/login) => {
            Response::html(templates::render_login(None))
        },
        (POST) (/login) => {
            let form = parse_form(req);
            let username = form.get("username").map(|s| s.as_str()).unwrap_or("");
            let password = form.get("password").map(|s| s.as_str()).unwrap_or("");
            match get_user_by_username(&conn, username) {
                Some(u) if bcrypt::verify(password, &u.password_hash).unwrap_or(false) => {
                    let token = create_session(&conn, u.id);
                    set_cookie(redirect("/"), "session", &token, 86400 * 30)
                }
                _ => Response::html(templates::render_login(Some("Invalid credentials")))
            }
        },
        (GET) (/register) => {
            Response::html(templates::render_register(None))
        },
        (POST) (/register) => {
            let form = parse_form(req);
            let username = form.get("username").map(|s| s.as_str()).unwrap_or("");
            let display_name = form.get("display_name").map(|s| s.as_str()).unwrap_or("");
            let email = form.get("email").map(|s| s.as_str()).unwrap_or("");
            let password = form.get("password").map(|s| s.as_str()).unwrap_or("");
            let password2 = form.get("password2").map(|s| s.as_str()).unwrap_or("");
            if password != password2 { return Response::html(templates::render_register(Some("Passwords don't match"))); }
            if username.len() < 3 || username.len() > 20 { return Response::html(templates::render_register(Some("Username 3-20 chars"))); }
            if password.len() < 8 { return Response::html(templates::render_register(Some("Password min 8"))); }
            match register_user(&conn, username, display_name, email, password) {
                Ok(uid) => {
                    let token = create_session(&conn, uid);
                    set_cookie(redirect("/"), "session", &token, 86400 * 30)
                }
                Err(e) => Response::html(templates::render_register(Some(&e)))
            }
        },
        (GET) (/logout) => {
            if let Some(t) = session_token.as_deref() { delete_session(&conn, t); }
            Response::from(set_cookie(redirect("/"), "session", "", 0))
        },
        (GET) (/b/{slug: String}) => {
            match get_board(&conn, &slug) {
                None => Response::html(templates::render_error(404, "Board not found", user.as_ref(), unread)).with_status_code(404),
                Some(board) => {
                    let role = role_of(user.as_ref());
                    if !check_perm(&conn, board.id, role, "can_read") {
                        return Response::html(templates::render_error(403, "No access", user.as_ref(), unread)).with_status_code(403);
                    }
                    let pg = req.get_param("page").and_then(|p| p.parse().ok()).unwrap_or(1i64);
                    let (threads, pages) = list_threads(&conn, board.id, pg);
                    let can_post = check_perm(&conn, board.id, role, "can_post");
                    Response::html(templates::render_board(&board, &threads, can_post, pg, pages, user.as_ref(), unread, flash.as_deref()))
                }
            }
        },
        (GET) (/b/{slug: String}/new) => {
            let u = match user.as_ref() { Some(u) => u, None => return redirect("/login") };
            match get_board(&conn, &slug) {
                None => Response::html(templates::render_error(404, "Board not found", Some(u), unread)).with_status_code(404),
                Some(board) => {
                    if !check_perm(&conn, board.id, &u.role, "can_post") {
                        return Response::html(templates::render_error(403, "No permission", Some(u), unread)).with_status_code(403);
                    }
                    Response::html(templates::render_new_thread(&board, Some(u), unread, None))
                }
            }
        },
        (POST) (/b/{slug: String}/new) => {
            let u = match user.as_ref() { Some(u) => u, None => return redirect("/login") };
            let board = match get_board(&conn, &slug) { Some(b) => b, None => return Response::html(templates::render_error(404, "Board not found", Some(u), unread)).with_status_code(404) };
            if !check_perm(&conn, board.id, &u.role, "can_post") {
                return Response::html(templates::render_error(403, "No permission", Some(u), unread)).with_status_code(403);
            }
            let form = parse_form(req);
            let title = form.get("title").map(|s| s.as_str()).unwrap_or("").trim();
            let content = form.get("content").map(|s| s.as_str()).unwrap_or("").trim();
            if title.is_empty() || content.is_empty() {
                return Response::html(templates::render_new_thread(&board, Some(u), unread, Some("Title and content required")));
            }
            let tid = create_thread_and_post(&conn, board.id, u.id, title, content);
            redirect(&format!("/t/{}", tid))
        },
        (GET) (/t/{id: i64}) => {
            let thread = match get_thread(&conn, id) { Some(t) => t, None => return Response::html(templates::render_error(404, "Thread not found", user.as_ref(), unread)).with_status_code(404) };
            let board = match get_board_by_id(&conn, thread.board_id) { Some(b) => b, None => return Response::html(templates::render_error(404, "Board not found", user.as_ref(), unread)).with_status_code(404) };
            let role = role_of(user.as_ref());
            if !check_perm(&conn, board.id, role, "can_read") {
                return Response::html(templates::render_error(403, "No access", user.as_ref(), unread)).with_status_code(403);
            }
            let pg = req.get_param("page").and_then(|p| p.parse().ok()).unwrap_or(1i64);
            let (posts, pages) = list_posts(&conn, id, pg);
            let can_comment = check_perm(&conn, board.id, role, "can_comment");
            let modp = is_mod(user.as_ref());
            if let Some(ref u) = user {
                conn.execute("UPDATE notifications SET read=1 WHERE user_id=?1 AND thread_id=?2", params![u.id, id]).ok();
            }
            Response::html(templates::render_thread(&thread, &board, &posts, can_comment, modp, pg, pages, user.as_ref(), unread))
        },
        (POST) (/t/{id: i64}/reply) => {
            let u = match user.as_ref() { Some(u) => u, None => return redirect("/login") };
            let thread = match get_thread(&conn, id) { Some(t) => t, None => return redirect("/") };
            if thread.locked { return redirect(&format!("/t/{}", id)); }
            let board = match get_board_by_id(&conn, thread.board_id) { Some(b) => b, None => return redirect("/") };
            if !check_perm(&conn, board.id, &u.role, "can_comment") {
                return Response::html(templates::render_error(403, "No permission", Some(u), unread)).with_status_code(403);
            }
            let form = parse_form(req);
            let content = form.get("content").map(|s| s.as_str()).unwrap_or("").trim();
            if content.is_empty() { return redirect(&format!("/t/{}", id)); }
            let post_id = create_reply(&conn, id, u.id, content);
            let total: i64 = conn.query_row("SELECT COUNT(*) FROM posts WHERE thread_id=?1", params![id], |r| r.get(0)).unwrap_or(1);
            let last_page = (total + PER_PAGE - 1) / PER_PAGE;
            redirect(&format!("/t/{}?page={}#p{}", id, last_page, post_id))
        },
        (POST) (/t/{id: i64}/pin) => {
            if !is_mod(user.as_ref()) { return redirect(&format!("/t/{}", id)); }
            conn.execute("UPDATE threads SET pinned = 1 - pinned WHERE id = ?1", params![id]).ok();
            redirect(&format!("/t/{}", id))
        },
        (POST) (/t/{id: i64}/lock) => {
            if !is_mod(user.as_ref()) { return redirect(&format!("/t/{}", id)); }
            conn.execute("UPDATE threads SET locked = 1 - locked WHERE id = ?1", params![id]).ok();
            redirect(&format!("/t/{}", id))
        },
        (POST) (/t/{id: i64}/delete) => {
            if !is_mod(user.as_ref()) { return redirect("/"); }
            let board_id: Option<i64> = conn.query_row("SELECT board_id FROM threads WHERE id=?1", params![id], |r| r.get(0)).ok();
            conn.execute("DELETE FROM threads WHERE id=?1", params![id]).ok();
            match board_id.and_then(|bid| get_board_by_id(&conn, bid)) {
                Some(b) => redirect(&format!("/b/{}?flash=Deleted", b.slug)),
                None => redirect("/")
            }
        },
        (POST) (/p/{id: i64}/delete) => {
            if !is_mod(user.as_ref()) { return redirect("/"); }
            let thread_id: Option<i64> = conn.query_row("SELECT thread_id FROM posts WHERE id=?1", params![id], |r| r.get(0)).ok();
            conn.execute("DELETE FROM posts WHERE id=?1", params![id]).ok();
            if let Some(tid) = thread_id {
                conn.execute("UPDATE threads SET reply_count = (SELECT COUNT(*)-1 FROM posts WHERE thread_id=?1) WHERE id=?1", params![tid]).ok();
                redirect(&format!("/t/{}", tid))
            } else {
                redirect("/")
            }
        },
        (GET) (/u/{username: String}) => {
            match get_user_by_username(&conn, &username) {
                None => Response::html(templates::render_error(404, "User not found", user.as_ref(), unread)).with_status_code(404),
                Some(profile) => {
                    let recent = user_recent_posts(&conn, profile.id);
                    Response::html(templates::render_profile(&profile, &recent, user.as_ref(), unread))
                }
            }
        },
        (GET) (/settings) => {
            match user.as_ref() {
                None => redirect("/login"),
                Some(u) => Response::html(templates::render_settings(u, unread, None, None))
            }
        },
        (POST) (/settings) => {
            let u = match user.as_ref() { Some(u) => u, None => return redirect("/login") };
            let form = parse_form(req);
            let display_name = form.get("display_name").map(|s| s.as_str()).unwrap_or(&u.display_name);
            let email = form.get("email").map(|s| s.as_str()).unwrap_or(&u.email);
            let avatar_url = form.get("avatar_url").map(|s| s.as_str()).unwrap_or("");
            let bio = form.get("bio").map(|s| s.as_str()).unwrap_or("");
            let links = form.get("links").map(|s| s.as_str()).unwrap_or("");
            let new_pw = form.get("new_password").map(|s| s.as_str()).unwrap_or("");
            let new_pw2 = form.get("new_password2").map(|s| s.as_str()).unwrap_or("");
            if !new_pw.is_empty() {
                if new_pw != new_pw2 { return Response::html(templates::render_settings(u, unread, Some("Passwords don't match"), None)); }
                if new_pw.len() < 8 { return Response::html(templates::render_settings(u, unread, Some("Password min 8"), None)); }
                let hash = bcrypt::hash(new_pw, 10).unwrap();
                conn.execute("UPDATE users SET password_hash=?1 WHERE id=?2", params![hash, u.id]).ok();
            }
            conn.execute("UPDATE users SET display_name=?1, email=?2, avatar_url=?3, bio=?4, links=?5 WHERE id=?6", params![display_name, email, avatar_url, bio, links, u.id]).ok();
            let updated = get_user_by_id(&conn, u.id).unwrap();
            let new_unread = count_unread(&conn, u.id);
            Response::html(templates::render_settings(&updated, new_unread, None, Some("Saved")))
        },
        (GET) (/notifications) => {
            let u = match user.as_ref() { Some(u) => u, None => return redirect("/login") };
            let pg = req.get_param("page").and_then(|p| p.parse().ok()).unwrap_or(1i64);
            let (notifs, pages) = list_notifications(&conn, u.id, pg);
            Response::html(templates::render_notifications(&notifs, pg, pages, u, unread))
        },
        (POST) (/notifications/read-all) => {
            if let Some(ref u) = user {
                conn.execute("UPDATE notifications SET read=1 WHERE user_id=?1", params![u.id]).ok();
            }
            redirect("/notifications")
        },
        (GET) (/admin/boards) => {
            let u = match user.as_ref() { Some(u) if u.role == "admin" => u, _ => return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403) };
            let boards = list_all_boards(&conn);
            Response::html(templates::render_admin_boards(&boards, u, unread, flash.as_deref()))
        },
        (POST) (/admin/boards) => {
            let u = match user.as_ref() { Some(u) if u.role == "admin" => u, _ => return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403) };
            let form = parse_form(req);
            let name = form.get("name").map(|s| s.as_str()).unwrap_or("");
            let slug = form.get("slug").map(|s| s.as_str()).unwrap_or("");
            let desc = form.get("description").map(|s| s.as_str()).unwrap_or("");
            let cat = form.get("category").map(|s| s.as_str()).unwrap_or("General");
            let pos: i64 = form.get("position").and_then(|s| s.parse().ok()).unwrap_or(0);
            conn.execute("INSERT INTO boards (name, slug, description, category, position) VALUES (?1,?2,?3,?4,?5)", params![name, slug, desc, cat, pos]).ok();
            let board_id = conn.last_insert_rowid();
            for role in &["guest","member","moderator"] {
                let cp = if *role == "guest" { 0 } else { 1 };
                conn.execute("INSERT INTO board_permissions (board_id,role,can_read,can_post,can_comment) VALUES (?1,?2,1,?3,?3)", params![board_id, role, cp]).ok();
            }
            let _ = u;
            redirect("/admin/boards?flash=Created")
        },
        (GET) (/admin/boards/{id: i64}/edit) => {
            let u = match user.as_ref() { Some(u) if u.role == "admin" => u, _ => return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403) };
            let board = match get_board_by_id(&conn, id) { Some(b) => b, None => return redirect("/admin/boards") };
            let perms = get_board_perms(&conn, id);
            Response::html(templates::render_admin_board_edit(&board, &perms, u, unread))
        },
        (POST) (/admin/boards/{id: i64}/edit) => {
            if !matches!(user.as_ref(), Some(u) if u.role == "admin") {
                return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403);
            }
            let form = parse_form(req);
            let name = form.get("name").map(|s| s.as_str()).unwrap_or("");
            let slug = form.get("slug").map(|s| s.as_str()).unwrap_or("");
            let desc = form.get("description").map(|s| s.as_str()).unwrap_or("");
            let cat = form.get("category").map(|s| s.as_str()).unwrap_or("General");
            let pos: i64 = form.get("position").and_then(|s| s.parse().ok()).unwrap_or(0);
            conn.execute("UPDATE boards SET name=?1,slug=?2,description=?3,category=?4,position=?5 WHERE id=?6", params![name, slug, desc, cat, pos, id]).ok();
            for role in &["guest","member","moderator"] {
                let cr = form.contains_key(&format!("perm_{}_read", role));
                let cp = form.contains_key(&format!("perm_{}_post", role));
                let cc = form.contains_key(&format!("perm_{}_comment", role));
                conn.execute("INSERT OR REPLACE INTO board_permissions (board_id,role,can_read,can_post,can_comment) VALUES (?1,?2,?3,?4,?5)", params![id, role, cr, cp, cc]).ok();
            }
            redirect(&format!("/admin/boards?flash=Updated"))
        },
        (GET) (/admin/boards/{id: i64}/delete) => {
            if !matches!(user.as_ref(), Some(u) if u.role == "admin") {
                return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403);
            }
            conn.execute("DELETE FROM boards WHERE id=?1", params![id]).ok();
            redirect("/admin/boards?flash=Deleted")
        },
        (GET) (/admin/users) => {
            let u = match user.as_ref() { Some(u) if u.role == "admin" => u, _ => return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403) };
            let pg = req.get_param("page").and_then(|p| p.parse().ok()).unwrap_or(1i64);
            let (users_list, pages) = list_users_admin(&conn, pg);
            let total: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap_or(0);
            Response::html(templates::render_admin_users(&users_list, pg, pages, total, u, unread))
        },
        (GET) (/admin/users/{id: i64}/edit) => {
            let u = match user.as_ref() { Some(u) if u.role == "admin" => u, _ => return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403) };
            let target = match get_user_by_id(&conn, id) { Some(t) => t, None => return redirect("/admin/users") };
            Response::html(templates::render_admin_user_edit(&target, u, unread, flash.as_deref()))
        },
        (POST) (/admin/users/{id: i64}/edit) => {
            if !matches!(user.as_ref(), Some(u) if u.role == "admin") {
                return Response::html(templates::render_error(403, "Forbidden", user.as_ref(), unread)).with_status_code(403);
            }
            let form = parse_form(req);
            let display_name = form.get("display_name").map(|s| s.as_str()).unwrap_or("");
            let role = form.get("role").map(|s| s.as_str()).unwrap_or("member");
            let badges_str = form.get("badges").map(|s| s.as_str()).unwrap_or("");
            let badges: Vec<String> = badges_str.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            let badges_json = serde_json::to_string(&badges).unwrap_or_else(|_| "[]".to_string());
            conn.execute("UPDATE users SET display_name=?1,role=?2,badges=?3 WHERE id=?4", params![display_name, role, badges_json, id]).ok();
            let new_pw = form.get("new_password").map(|s| s.as_str()).unwrap_or("");
            if !new_pw.is_empty() {
                let hash = bcrypt::hash(new_pw, 10).unwrap();
                conn.execute("UPDATE users SET password_hash=?1 WHERE id=?2", params![hash, id]).ok();
            }
            redirect(&format!("/admin/users/{}/edit?flash=Updated", id))
        },
        _ => {
            Response::html(templates::render_error(404, "Page not found", user.as_ref(), unread)).with_status_code(404)
        }
    )
}

fn main() {
    let db_path = std::env::var("FORUM_DB").unwrap_or_else(|_| "forum.db".to_string());
    let port = std::env::var("PORT").unwrap_or_else(|_| "5057".to_string());
    let addr = format!("0.0.0.0:{}", port);
    let conn = open_db(&db_path);
    init_db(&conn);
    drop(conn);
    eprintln!("Forum running on http://{}", addr);
    eprintln!("Default login: admin / admin");
    let db = db_path.clone();
    rouille::start_server(&addr, move |req| handle(req, &db));
}
