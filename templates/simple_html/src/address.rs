//! Restricted HTTPS document references. Origin grants remain a host decision.
//! Non-ASCII paths must be percent encoded. Ambiguous forms need custom handling.

const INVALID: &str = "factory.address";
pub(crate) const MAX_LINK: usize = 4096;

fn check(value: &str) -> Result<(), String> {
    let bytes = value.as_bytes();
    if value.is_empty() || bytes.len() > MAX_LINK {
        return Err(INVALID.into());
    }
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'%' {
            if !bytes
                .get(i + 1..i + 3)
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
            {
                return Err(INVALID.into());
            }
        } else if !byte.is_ascii_alphanumeric() && !b"-._~!$&'()*+,;=:@/?".contains(&byte) {
            return Err(INVALID.into());
        }
    }
    Ok(())
}

pub(crate) fn origin(value: &str) -> Result<&str, String> {
    check(value)?;
    let raw = value.strip_prefix("https://").ok_or(INVALID)?;
    let authority = raw.split(['/', '?']).next().ok_or(INVALID)?;
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            if port.starts_with(['0', '+']) || matches!(port.parse::<u16>(), Err(_) | Ok(443)) {
                return Err(INVALID.into());
            }
            host
        }
        None => authority,
    };
    if host.len() > 253
        || !host.ends_with(|c: char| c.is_ascii_lowercase())
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
    {
        return Err(INVALID.into());
    }
    Ok(&value[.."https://".len() + authority.len()])
}

/// Resolve a checked document or network-path reference, preserving query bytes.
/// Callers still need to check the resolved origin for the requested operation.
pub fn resolve(document: &str, reference: &str) -> Result<String, String> {
    let root = origin(document)?;
    check(reference)?;
    let joined = if reference.starts_with("https://") {
        reference.to_owned()
    } else if reference.starts_with("//") {
        format!("https:{reference}")
    } else if reference.starts_with('/') {
        format!("{root}{reference}")
    } else {
        let path = document.split('?').next().ok_or(INVALID)?;
        if reference.starts_with('?') {
            format!("{path}{reference}")
        } else {
            if reference
                .split(['/', '?'])
                .next()
                .is_some_and(|first| first.contains(':'))
            {
                return Err(INVALID.into());
            }
            let dir = path[root.len()..]
                .rsplit_once('/')
                .map_or("", |(dir, _)| dir);
            format!("{root}{dir}/{reference}")
        }
    };
    let root = origin(&joined)?;
    let suffix = &joined[root.len()..];
    let (path, query) = suffix.split_at(suffix.find('?').unwrap_or(suffix.len()));
    let mut out = root.to_owned();
    let mut parts = path.strip_prefix('/').unwrap_or(path).split('/').peekable();
    while let Some(part) = parts.next() {
        // Match literal and percent-encoded dot segments, never encoded slashes.
        if part.len() <= 6 && (part.contains('.') || part.contains('%')) {
            let dots = part.to_ascii_lowercase().replace("%2e", ".");
            if dots == ".." || dots == "." {
                if dots == ".." {
                    out.truncate(
                        out[root.len()..]
                            .rfind('/')
                            .map_or(root.len(), |i| root.len() + i),
                    );
                }
                if parts.peek().is_none() {
                    out.push('/');
                }
                continue;
            }
        }
        out.push('/');
        out.push_str(part);
    }
    out.push_str(query);
    if out.len() > MAX_LINK {
        return Err(INVALID.into());
    }
    Ok(out)
}
