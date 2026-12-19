//! GraphQL schema that maps every `archive-core` type one-to-one.
//!
//! Because GraphQL clients select the exact fields they want, the server only
//! returns what is requested — there is no over-fetching and no wasted
//! tokens/bytes compared to a fixed REST response.

use archive_core::{
    Action as CoreAction, Entry as CoreEntry, Options as CoreOptions, Progress as CoreProgress,
    Report as CoreReport,
};
use async_graphql::{Enum, InputObject, Object, SimpleObject};

// ---------------------------------------------------------------------------
// GraphQL types — each mirrors an archive-core type field-for-field.
// ---------------------------------------------------------------------------

/// Mirrors `archive_core::Action`.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum Action {
    Create,
    Extract,
    List,
    Test,
}

/// Mirrors `archive_core::Options`. Used as input for archive operations.
#[derive(InputObject)]
pub struct OptionsInput {
    pub mode: String,
    pub threads: usize,
    pub memory_mb: u64,
    pub level: Option<u32>,
    pub method: String,
    pub solid: bool,
    pub password: Option<String>,
    pub limit: u64,
}

/// Mirrors `archive_core::Progress`.
#[derive(SimpleObject)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub name: String,
    pub algorithm: String,
    pub workers: usize,
    pub archive_bytes: u64,
    pub entries: usize,
}

/// Mirrors `archive_core::Entry`.
#[derive(SimpleObject)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub directory: bool,
}

/// Mirrors `archive_core::Report`.
#[derive(SimpleObject)]
pub struct Report {
    pub entries: Vec<Entry>,
    pub stats: Progress,
}

// ---------------------------------------------------------------------------
// Mapping helpers (archive-core -> GraphQL).
// ---------------------------------------------------------------------------

fn map_action(a: Action) -> CoreAction {
    match a {
        Action::Create => CoreAction::Create,
        Action::Extract => CoreAction::Extract,
        Action::List => CoreAction::List,
        Action::Test => CoreAction::Test,
    }
}

fn map_progress(p: &CoreProgress) -> Progress {
    Progress {
        done: p.done,
        total: p.total,
        name: p.name.clone(),
        algorithm: p.algorithm.clone(),
        workers: p.workers,
        archive_bytes: p.archive_bytes,
        entries: p.entries,
    }
}

fn map_entry(e: &CoreEntry) -> Entry {
    Entry {
        name: e.name.clone(),
        size: e.size,
        directory: e.directory,
    }
}

fn map_report(r: &CoreReport) -> Report {
    Report {
        entries: r.entries.iter().map(map_entry).collect(),
        stats: map_progress(&r.stats),
    }
}

fn map_options(input: &OptionsInput) -> CoreOptions {
    CoreOptions {
        mode: input.mode.clone(),
        threads: input.threads,
        memory_mb: input.memory_mb,
        level: input.level,
        dictionary_mib: None,
        method: input.method.clone(),
        solid: input.solid,
        password: input.password.clone(),
        encrypt_names: false,
        comment: None,
        limit: input.limit,
    }
}

// ---------------------------------------------------------------------------
// Query root.
// ---------------------------------------------------------------------------

pub struct QueryRoot;

#[Object]
impl QueryRoot {
    /// Run an archive-core action (list/create/extract/test) and return the
    /// full report. The client picks which fields of `entries` and `stats` it
    /// wants, so nothing extra is transmitted.
    async fn archive_report(
        &self,
        action: Option<Action>,
        inputs: Vec<String>,
        output: Option<String>,
        options: Option<OptionsInput>,
    ) -> async_graphql::Result<Report> {
        use std::path::{Path, PathBuf};
        use std::sync::atomic::AtomicBool;

        let action = match action {
            Some(a) => map_action(a),
            None => CoreAction::List,
        };

        let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
        if inputs.is_empty() {
            return Err("Select at least one input".into());
        }

        let output = output.as_deref().map(Path::new);
        let options = options.map_or_else(CoreOptions::default, |o| map_options(&o));
        let cancel = AtomicBool::new(false);

        let report = archive_core::run(action, &inputs, output, &options, &cancel, |_| {})
            .map_err(|e| format!("{e}"))?;

        Ok(map_report(&report))
    }

    /// Static sample entry so the schema can be introspected without touching
    /// the filesystem. Clients still only request the fields they need.
    async fn sample_entry(&self) -> Entry {
        Entry {
            name: "example.txt".into(),
            size: 1234,
            directory: false,
        }
    }
}

pub type Schema = async_graphql::Schema<
    QueryRoot,
    async_graphql::EmptyMutation,
    async_graphql::EmptySubscription,
>;

pub fn build_schema() -> Schema {
    Schema::build(
        QueryRoot,
        async_graphql::EmptyMutation,
        async_graphql::EmptySubscription,
    )
    .finish()
}
