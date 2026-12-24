-- Версия 1: настройки, история, закладки, сессия. Время — миллисекунды Unix (UTC).
-- Выпущенный файл схемы не меняется: следующая версия — новый файл в MIGRATIONS (db.rs).

-- Значения — JSON. Паролей и ключей API здесь нет, их место — Keychain.
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Служебное состояние браузера (как закончился прошлый запуск).
CREATE TABLE state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- История: страница и её посещения. `visits` и `last_visit` повторяют таблицу `visits`,
-- чтобы подсказкам и поиску не считать их каждый раз.
CREATE TABLE pages (
    id         INTEGER PRIMARY KEY,
    url        TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL,
    -- Хост без `www.`: по нему удаляется история сайта.
    site       TEXT NOT NULL,
    visits     INTEGER NOT NULL,
    last_visit INTEGER NOT NULL
);

CREATE TABLE visits (
    id   INTEGER PRIMARY KEY,
    page INTEGER NOT NULL REFERENCES pages (id) ON DELETE CASCADE,
    at   INTEGER NOT NULL
);
CREATE INDEX visits_at ON visits (at);
CREATE INDEX visits_page ON visits (page, at);

-- Закладки и папки (у папки `url` пустой).
CREATE TABLE bookmarks (
    id       INTEGER PRIMARY KEY,
    parent   INTEGER REFERENCES bookmarks (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title    TEXT NOT NULL,
    url      TEXT,
    added    INTEGER NOT NULL
);
CREATE INDEX bookmarks_parent ON bookmarks (parent, position);
CREATE INDEX bookmarks_url ON bookmarks (url);

-- Открытые окна и вкладки. Окна по давности: последнее — то, что было активным.
CREATE TABLE session_windows (
    position INTEGER PRIMARY KEY,
    active   INTEGER NOT NULL,
    x        INTEGER,
    y        INTEGER,
    width    INTEGER,
    height   INTEGER
);

CREATE TABLE session_tabs (
    window     INTEGER NOT NULL REFERENCES session_windows (position) ON DELETE CASCADE,
    position   INTEGER NOT NULL,
    url        TEXT NOT NULL,
    title      TEXT NOT NULL,
    favicon    TEXT,
    site_color TEXT,
    pinned     INTEGER NOT NULL,
    muted      INTEGER NOT NULL,
    PRIMARY KEY (window, position)
) WITHOUT ROWID;
