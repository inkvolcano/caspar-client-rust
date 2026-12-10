//! Port of `Repository/Models/RepositoryChangeModel`.

/// What a repository told the client about one story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryChange {
    kind: ChangeKind,
    story_id: String,
    data: String,
}

/// Change kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// A story was added or changed.
    Add,
    /// A story was removed.
    Remove,
}

impl ChangeKind {
    /// The type string the original stores: "ADD" or "REMOVE".
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeKind::Add => "ADD",
            ChangeKind::Remove => "REMOVE",
        }
    }
}

impl RepositoryChange {
    /// A change that adds story `story_id` with `data`.
    pub fn add(story_id: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            kind: ChangeKind::Add,
            story_id: story_id.into(),
            data: data.into(),
        }
    }

    /// A change that removes story `story_id`.
    pub fn remove(story_id: impl Into<String>) -> Self {
        Self {
            kind: ChangeKind::Remove,
            story_id: story_id.into(),
            data: String::new(),
        }
    }

    /// The kind.
    pub fn kind(&self) -> ChangeKind {
        self.kind
    }

    /// `getType()`: "ADD" or "REMOVE".
    pub fn get_type(&self) -> &'static str {
        self.kind.as_str()
    }

    /// The story id.
    pub fn story_id(&self) -> &str {
        &self.story_id
    }

    /// The story's rundown XML for an ADD; empty for a REMOVE.
    pub fn data(&self) -> &str {
        &self.data
    }
}
