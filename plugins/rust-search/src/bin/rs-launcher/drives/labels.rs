use winrust_common::{tr, trf};

pub(super) fn reinstall() -> &'static str {
    tr!("rust_search.reinstall_rust_search")
}

pub(super) fn missing(drives: &str) -> String {
    trf!("rust_search.not_indexed", drives = drives)
}

pub(super) fn confirm(d: char) -> String {
    trf!("rust_search.create_a_system_task_to", d = d)
}

pub(super) fn outcome(ok: bool) -> &'static str {
    if ok {
        tr!("rust_search.task_started_search_again_in")
    } else {
        tr!("rust_search.could_not_start_indexing_check")
    }
}

pub(super) fn recover(drives: &str) -> String {
    trf!("rust_search.check_index", drives = drives)
}

pub(super) fn resume(d: char) -> String {
    trf!("rust_search.resume_index", d = d)
}
