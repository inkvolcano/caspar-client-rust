//! Prints `caspar_db::dump::dump` of a database file. Used by oracle/db_oracle.sh.

fn main() {
    let path = std::env::args().nth(1).expect("usage: dbdump <database>");
    let conn =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("open database");
    print!("{}", caspar_db::dump::dump(&conn).expect("dump database"));
}
