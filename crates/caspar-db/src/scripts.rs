//! `src/Core/Sql`: the schema of a new database and the change scripts that
//! bring an older one up to date, byte for byte as the C++ client compiles them
//! in as Qt resources.

/// `DATABASE_VERSION` from `src/Common/Version.h.in`.
pub const DATABASE_VERSION: i32 = 262;

/// `Schema.sql`. It declares itself version 239; `create` then stamps the
/// database with [`DATABASE_VERSION`] without running any change script.
pub const SCHEMA: &str = include_str!("../sql/Schema.sql");

macro_rules! scripts {
    ($($n:literal),* $(,)?) => {
        /// `ChangeScript-<n>.sql`, for every number there is one.
        pub fn change_script(number: i32) -> Option<&'static str> {
            match number {
                $($n => Some(include_str!(concat!("../sql/ChangeScript-", stringify!($n), ".sql"))),)*
                _ => None,
            }
        }

        /// The numbers of every change script, in order.
        pub const CHANGE_SCRIPTS: &[i32] = &[$($n),*];
    };
}

scripts!(
    208, 209, 210, 211, 212, 213, 214, 215, 216, 217, 218, 219, 220, 221, 222, 223, 224, 225, 226,
    227, 228, 229, 230, 231, 232, 233, 234, 235, 236, 237, 238, 239, 240, 241, 242, 243, 244, 245,
    246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 261, 262,
);

/// How the C++ client cuts a script into statements: `QString::split(";")`,
/// skipping pieces that are only whitespace. Naive on purpose - a `;` inside a
/// string literal or a comment would cut a statement in two - because that is
/// what every database in the field was built with, and no script has one.
pub fn statements(script: &str) -> impl Iterator<Item = &str> {
    script.split(';').filter(|piece| !piece.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_script_up_to_the_database_version_is_present() {
        let expected: Vec<i32> = (208..=DATABASE_VERSION).collect();
        assert_eq!(CHANGE_SCRIPTS, expected.as_slice());
        for &n in CHANGE_SCRIPTS {
            assert!(change_script(n).is_some_and(|s| !s.trim().is_empty()));
        }
        assert_eq!(change_script(207), None);
        assert_eq!(change_script(DATABASE_VERSION + 1), None);
    }

    #[test]
    fn no_statement_is_only_a_comment() {
        // Qt fails such a piece ("No query"), which would stop an upgrade.
        for text in
            std::iter::once(SCHEMA).chain(CHANGE_SCRIPTS.iter().filter_map(|&n| change_script(n)))
        {
            for piece in statements(text) {
                let code: String = piece
                    .lines()
                    .map(|line| line.split("--").next().unwrap_or(""))
                    .collect();
                assert!(!code.trim().is_empty(), "comment-only statement: {piece:?}");
            }
        }
    }
}
