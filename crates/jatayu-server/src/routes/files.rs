//! A file's bytes, its page, and one chunk of an upload.

use super::*;

// ---- files: a file's bytes, one chunk of an upload -------------------------
//
// The twins of `jatayu-app/src/protocol/files.rs`'s `jatayu://files/file/{id}`
// and of the shell's `upload_chunk` command, over HTTP. Unlike a blob, a file
// is not content-addressed: its bytes can change under the same id, and its
// type is the catalog's word for it rather than anything sniffed from the
// bytes -- so what comes out of here is held to a stricter rule than a blob.

/// Most one chunk of an upload may carry. The shells send four megabytes; twice
/// that leaves room for a client that rounds up and keeps a chunk from being a
/// way to make the server hold a great deal before it has read a byte of it.
pub(super) const MAX_UPLOAD_CHUNK_BYTES: usize = 8 * 1024 * 1024;

/// The largest file answered whole when nothing asked for a part of it.
///
/// [`jatayu_core::media::plan`] answers a request with no `Range` -- an
/// `<img>`, a `fetch()` -- with the first eight megabytes and a `206`, which a
/// film's player asks for and goes back for the rest of, but which a picture
/// does not: it draws what it was sent. A twenty-five megabyte photograph would
/// show as the top third of one. So up to this size the answer is the file; past
/// it, which only a film or an archive is, the planner decides. Not larger,
/// because a response is a buffer in memory, here and in the shell.
pub const WHOLE_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// What a file is answered with when it is opened as a document rather than
/// drawn: the policy `jatayu-app/src/protocol/mod.rs` sends every `jatayu:`
/// response with. A catalogued file is whatever bytes somebody put in the
/// folder -- an HTML page a person saved, a mail attachment -- and the type it
/// is served as is the catalog's, so one that is `text/html` would, opened at
/// this address, run its script as part of the page that served it. `sandbox`
/// gives it an opaque origin and no script; as an `<img>` or a `<video>`, which
/// is all the interface asks for, the policy does nothing at all.
const FILE_DOCUMENT_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

/// Where an interactive page in Files -- an infographic's -- is served, apart
/// from [`path::FILE_ROUTE`]'s bytes: see [`get_file_page`].
pub const FILE_PAGE_ROUTE: &str = "/v1/files/page/{id}";

/// What a page the assistant wrote is served under. It runs its own inline
/// scripts and nothing else: `sandbox allow-scripts` without
/// `allow-same-origin` gives it an opaque origin, so it can read nothing of
/// the app's -- cookies, storage, the vault's other routes -- and can neither
/// navigate the app nor open windows or forms, and the rest of the policy
/// shuts every way out (fetches, frames, workers, forms). Only the app's own
/// pages may frame it. The twin of `jatayu-app/src/protocol/mod.rs`'s.
///
/// No policy of the page's own can stop it navigating its frame elsewhere
/// (`location = ...`) with what it holds in the address. The framing page's
/// `frame-src` does: every navigation of a frame is checked against it, and
/// the web app's (`web::routes`) and the app's (`tauri.conf.json`) name only
/// themselves. Widening either lets a page the model wrote send its data
/// out, which is why a video plays in a page of the app's own that may frame
/// what the window may not ([`super::VIDEO_PAGE`]).
pub const FILE_PAGE_POLICY: &str = "sandbox allow-scripts; default-src 'none'; \
    script-src 'unsafe-inline'; style-src 'unsafe-inline' data:; img-src data: blob:; \
    font-src data:; media-src data: blob:; connect-src 'none'; frame-src 'none'; \
    worker-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'self'";

/// What to send for a file of `total` bytes and an optional `Range`: the
/// whole of it when it is small enough and nothing asked for less (see
/// [`WHOLE_FILE_BYTES`]), and what [`jatayu_core::media::plan`] says
/// otherwise. One function for the server and the desktop shell, so a range
/// means the same thing in both.
pub fn file_plan(total: u64, range: Option<&str>) -> jatayu_core::media::ResponsePlan {
    let asked = range.is_some_and(|r| jatayu_core::media::parse_range(r, total).is_some());
    if !asked && total <= WHOLE_FILE_BYTES {
        return jatayu_core::media::ResponsePlan { start: 0, len: total, total, partial: false };
    }
    jatayu_core::media::plan(total, range)
}

/// A file's type as its response header, from the catalog's word for it: kept
/// if it is a plausible header value, `application/octet-stream` if not. The
/// catalog is not sniffed, but nor is it trusted to hold nothing that would
/// make a response unbuildable.
pub fn file_content_type(mime: &str) -> &str {
    if !mime.is_empty() && mime.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        mime
    } else {
        "application/octet-stream"
    }
}

/// How long a webview may keep a file's bytes. A year for an address whose
/// `?v=` is the version the file has right now
/// ([`jatayu_core::Vault::file_version_is_current`]) -- so a changed file
/// has another address -- and never otherwise, because a file's bytes can
/// change under the same id, and under the same `?v=` until the catalog
/// catches up. Never `immutable`, as a blob's are.
pub fn file_cache_control(current: bool) -> &'static str {
    if current { "private, max-age=31536000" } else { "no-cache" }
}

/// What a request for a file asked for, read: the bytes, and what a response
/// made from them needs to say.
pub struct FileSlice {
    /// The catalog's type for the file.
    pub mime: String,
    pub plan: jatayu_core::media::ResponsePlan,
    pub bytes: Vec<u8>,
    /// The request named the version the file has now, so the answer may be
    /// kept ([`file_cache_control`]).
    pub current: bool,
}

/// Read what a request for a file asked for. Blocking; callers run it off the
/// async runtime.
///
/// The length comes from the disk and the type from the catalog, and the bytes
/// are read after both, so a file that changed in between answers an error to
/// try again rather than a body that disagrees with its own headers.
pub fn read_file_slice(
    vault: &jatayu_core::Vault,
    id: FileId,
    range: Option<&str>,
    version: Option<&str>,
) -> Result<FileSlice, CommandError> {
    let mime = vault.file(id)?.mime;
    let current = match version.filter(|v| !v.is_empty()) {
        Some(v) => vault.file_version_is_current(id, v)?,
        None => false,
    };
    let total = vault.file_len(id)?;
    let plan = file_plan(total, range);
    let bytes = vault.read_file_range(id, plan.start, plan.len)?;
    if bytes.len() as u64 != plan.len {
        return Err(CommandError::new("io", "that file changed while it was being read"));
    }
    Ok(FileSlice { mime, plan, bytes, current })
}

#[derive(Deserialize)]
pub(super) struct FileVersion {
    /// `?v=`: what the interface versions an address by. Cached only when it
    /// is the version the file has now -- see [`file_cache_control`].
    v: Option<String>,
}

/// Who is asking for a file, and whether they may have it: the file's id and
/// the unlocked vault it is in.
///
/// The scope is checked here, not left to a command table, because this is not
/// a command: a paired device holding no `Files` scope may not read the folder
/// through the one route that does not go through [`call`].
async fn open_file(
    Authed { ctx, rt, .. }: Authed,
    id: &str,
) -> Answer<(FileId, Arc<jatayu_core::Vault>)> {
    ctx.require(Scope::Files)?;
    let id = FileId::parse(id).map_err(|_| CommandError::new("invalid", "not a file address"))?;

    let vault = rt.service.require_unlocked()?;
    // One made by another part -- a clinical document's page or a meal's
    // photograph (Health), a mail attachment (Mail), a picture from a journal
    // entry (Journals) -- is that part's to show as much as Files': a device
    // holding only `Files` reads the folder, not somebody's lab reports.
    let origin = {
        let vault = vault.clone();
        jatayu_service::blocking(move || Ok(vault.file(id)?.origin)).await?
    };
    if !jatayu_service::domains::files::sees_origin(&ctx, origin) {
        return Err(CommandError::new(
            jatayu_service::error::codes::FORBIDDEN,
            "that file belongs to another part of Jatayu, which this connection is not \
             allowed to reach",
        )
        .into());
    }
    Ok((id, vault))
}

/// Serve part of a file, honouring `Range`.
pub(super) async fn get_file(
    State((_, transport)): Ctxt,
    Path(id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<FileVersion>,
    Media(authed): Media,
) -> Answer<Response> {
    let (id, vault) = open_file(authed, &id).await?;
    let range = header_str(&headers, "range");
    let version = q.v;
    let FileSlice { mime, plan, bytes, current } = jatayu_service::blocking(move || {
        read_file_slice(&vault, id, range.as_deref(), version.as_deref())
    })
    .await?;

    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, file_content_type(&mime))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        .header(header::CACHE_CONTROL, vault_cache_control(transport, file_cache_control(current)))
        .header("x-content-type-options", "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, FILE_DOCUMENT_POLICY);
    response = if plan.partial {
        response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_RANGE, plan.content_range())
    } else {
        response.status(StatusCode::OK)
    };
    response
        .body(axum::body::Body::from(bytes))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

/// Serve an interactive page kept in Files -- an infographic -- to be shown
/// in a frame, never as part of the app: the same checks as [`get_file`], and
/// only for a file the catalog says is `text/html`, which is answered whole
/// under [`FILE_PAGE_POLICY`]. Anything else is not found, so this is no way
/// to read a file that is not a page.
pub(super) async fn get_file_page(
    State((_, transport)): Ctxt,
    Path(id): Path<String>,
    Query(q): Query<FileVersion>,
    Media(authed): Media,
) -> Answer<Response> {
    let (id, vault) = open_file(authed, &id).await?;
    let version = q.v;
    let FileSlice { bytes, current, .. } = jatayu_service::blocking(move || {
        if !vault.file(id)?.mime.eq_ignore_ascii_case("text/html") {
            return Err(CommandError::new(
                jatayu_service::error::codes::NOT_FOUND,
                "that file is not a page",
            ));
        }
        read_file_slice(&vault, id, None, version.as_deref())
    })
    .await?;
    // Held to the same as a page made now, however long it has been kept.
    let bytes = jatayu_service::host::pages::without_outside(&String::from_utf8_lossy(&bytes))?
        .into_bytes();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        .header(header::CACHE_CONTROL, vault_cache_control(transport, file_cache_control(current)))
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "no-referrer")
        .header(header::CONTENT_SECURITY_POLICY, FILE_PAGE_POLICY)
        // No policy covers a DNS prefetch, and a name looked up could carry
        // what the page holds.
        .header("x-dns-prefetch-control", "off")
        .body(axum::body::Body::from(bytes))
        .map_err(|e| CommandError::new("internal", e.to_string()).into())
}

#[derive(Deserialize)]
pub(super) struct UploadOffset {
    /// Where in the file this chunk begins. Read as text and parsed after
    /// authentication, so a caller with no token is refused as such rather
    /// than told what is wrong with its query.
    offset: Option<String>,
}

/// One chunk of an upload begun with the `begin_upload` command, as raw bytes,
/// at `?offset=`. Answers the bytes received so far.
///
/// The same door the desktop shell's `upload_chunk` command is: both call
/// `domains::files::upload_chunk`, which decides what an offset that is not
/// where the upload has got to means. Bytes, not JSON, so it is not a command.
pub(super) async fn upload_file_chunk(
    Path(upload): Path<String>,
    Query(q): Query<UploadOffset>,
    Api(Authed { ctx, rt, .. }): Api,
    body: axum::body::Body,
) -> Answer<Json<u64>> {
    ctx.require(Scope::Files)?;
    let offset = q
        .offset
        .as_deref()
        .and_then(|o| o.parse::<u64>().ok())
        .ok_or_else(|| CommandError::new("invalid", "an upload chunk needs an ?offset="))?;
    let bytes = read_body(body, MAX_UPLOAD_CHUNK_BYTES).await?;
    let received = jatayu_service::domains::files::upload_chunk(
        rt.service.clone(),
        ctx,
        upload,
        offset,
        bytes,
    )
    .await?;
    Ok(Json(received))
}
