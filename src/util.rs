use percent_encoding::{AsciiSet, CONTROLS, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};

const QUERY_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'&')
    .add(b'+')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'=');

const PATH_SEGMENT_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Percent-encode a path that may contain `/` separators (e.g. file paths, tag names).
/// Unreserved characters (A-Z a-z 0-9 - . _ ~) are left as-is.
pub fn enc_path(p: &str) -> String {
    p.split('/')
        .map(|seg| utf8_percent_encode(seg, PATH_SEGMENT_SET).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn enc_query(s: &str) -> String {
    utf8_percent_encode(s, QUERY_ENCODE_SET).to_string()
}

pub fn repo_path(owner: &str, repo: &str, rest: &str) -> String {
    format!(
        "repos/{}/{}/{}",
        enc_path(owner),
        enc_path(repo),
        enc_path(rest)
    )
}

/// Resolve pagination inputs shared by list tools. `after` is a cursor holding the
/// 1-based page number, mirroring the GitHub connector's cursor pagination.
pub fn resolve_page(page: Option<u64>, after: Option<String>, per_page: Option<u64>) -> (u64, u64) {
    let per_page = per_page.unwrap_or(30).clamp(1, 100);
    let page = match after {
        Some(cursor) => cursor.parse::<u64>().unwrap_or(1).max(1),
        None => page.unwrap_or(1).max(1),
    };
    (page, per_page)
}

pub fn page_info(page: u64, per_page: u64, total: Option<u64>, items_len: usize) -> Value {
    let has_next = match total {
        Some(t) => page.saturating_mul(per_page) < t,
        None => items_len as u64 == per_page,
    };
    let end_cursor = if has_next {
        Value::String((page + 1).to_string())
    } else {
        Value::Null
    };
    json!({
        "page": page,
        "perPage": per_page,
        "hasNextPage": has_next,
        "hasPreviousPage": page > 1,
        "startCursor": if page > 1 { Value::String((page - 1).to_string()) } else { Value::Null },
        "endCursor": end_cursor,
        "totalCount": total,
    })
}

pub fn paged(items: Value, page: u64, per_page: u64, total: Option<u64>) -> Value {
    let n = items.as_array().map(|a| a.len()).unwrap_or(0);
    json!({
        "items": items,
        "pageInfo": page_info(page, per_page, total, n),
    })
}

/// Keep only the requested top-level keys of every item (the `fields` parameter of
/// the GitHub connector's list/search tools).
pub fn project_fields(items: &mut Value, fields: &Option<Vec<String>>) {
    let Some(fields) = fields else { return };
    let Some(arr) = items.as_array_mut() else {
        return;
    };
    for item in arr.iter_mut() {
        if let Some(obj) = item.as_object_mut() {
            let keep: Vec<String> = fields.clone();
            obj.retain(|k, _| keep.iter().any(|f| f == k));
        }
    }
}

pub fn q(pairs: Vec<(&str, String)>) -> Vec<(String, String)> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}
