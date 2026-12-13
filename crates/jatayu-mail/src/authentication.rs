//! Whether a message's own mail server said its sender is who it claims to be.
//!
//! A mail server that checks the mail it takes in writes its findings in an
//! `Authentication-Results` header (RFC 8601): `mx.example.net; dkim=pass
//! header.d=shop.example; spf=pass smtp.mailfrom=bounce@shop.example;
//! dmarc=pass header.from=shop.example`. The receiving server writes its own
//! at the very top, above whatever the sender or a server on the way put
//! there, so only the topmost one's server is listened to
//! ([`of_the_receiving_server`]).
//!
//! Nothing here checks a signature. It reads what the server concluded, and
//! only answers what a person needs to know before a message's pictures load by
//! themselves: was the `From` domain vouched for, or did the server say it was
//! not. A forged message in a company's name is the one that must never open
//! its pictures, since opening them tells whoever sent it that the address is
//! read.

use jatayu_core::screentime::domain::registrable;

/// The findings of the server that took the message in, as one header: the
/// topmost of `headers`, which are in the message's order, and any other from
/// the same organisation. iCloud writes a header for each check, under names
/// of one domain (`dmarc.icloud.com`, `spf.icloud.com`), and the topmost may
/// say nothing of the sender.
///
/// A sender can put the same name on a header of their own further down. That
/// gains them nothing: what [`authenticated`] is asked for is a failure, and a
/// failure in any of them stands whatever the others say.
pub fn of_the_receiving_server<'a>(headers: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut found: Option<(String, String)> = None;
    for header in headers {
        let header = header.trim();
        let server = server_of(header);
        match &mut found {
            None => found = Some((server, header.to_string())),
            Some((first, joined)) if !server.is_empty() && *first == server => {
                if let Some((_, results)) = header.split_once(';') {
                    joined.push_str("; ");
                    joined.push_str(results.trim());
                }
            }
            Some(_) => {}
        }
    }
    found.map(|(_, joined)| joined)
}

/// The registered domain of the server a header names first.
fn server_of(header: &str) -> String {
    let id = strip_comments(header);
    let id = id.split(';').next().unwrap_or_default();
    registrable(id.split_whitespace().next().unwrap_or_default())
}

/// What the header says about `from_domain`, the domain of the message's `From`
/// address.
///
/// - `Some(true)`: DMARC passed, or DKIM or SPF passed for the same registered
///   domain as the `From` address (an aligned pass).
/// - `Some(false)`: DMARC failed, or every result there is a failure.
/// - `None`: no usable result, or only passes for some other domain -- a mailing
///   service signing on a company's behalf -- which proves nothing either way.
pub fn authenticated(header: &str, from_domain: &str) -> Option<bool> {
    let from = registrable(from_domain);
    if from.is_empty() {
        return None;
    }
    let header = strip_comments(header);
    let mut dmarc: Option<bool> = None;
    let mut aligned_pass = false;
    let mut failed = false;
    let mut passed = false;
    // The first part is the server's name and a version, not a result.
    for part in header.split(';').skip(1) {
        let mut words = part.split_whitespace();
        let Some((method, result)) = words.next().and_then(|w| w.split_once('=')) else {
            continue;
        };
        let method = method.to_ascii_lowercase();
        let result = result.to_ascii_lowercase();
        let pass = result == "pass";
        let fail = matches!(result.as_str(), "fail" | "softfail" | "permerror" | "temperror");
        match method.as_str() {
            "dmarc" => {
                if pass {
                    dmarc.get_or_insert(true);
                } else if fail {
                    dmarc = Some(false);
                }
            }
            "dkim" | "spf" | "dkim-adsp" | "auth" => {
                if pass {
                    passed = true;
                    let domain = words
                        .filter_map(|w| w.split_once('='))
                        .find(|(name, _)| aligned_property(&method, name))
                        .map(|(_, value)| domain_of(value));
                    if domain.is_some_and(|d| !d.is_empty() && registrable(&d) == from) {
                        aligned_pass = true;
                    }
                } else if fail {
                    failed = true;
                }
            }
            _ => {}
        }
    }
    match dmarc {
        Some(answer) => Some(answer),
        None if aligned_pass => Some(true),
        None if failed && !passed => Some(false),
        None => None,
    }
}

/// Which property of a DKIM or SPF result names the domain that vouched.
fn aligned_property(method: &str, name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    match method {
        "dkim" => name == "header.d" || name == "header.i",
        "spf" => name == "smtp.mailfrom" || name == "smtp.helo",
        _ => false,
    }
}

/// The domain in a property's value: the part after `@` when it is an address
/// (`@shop.example`, `bounce@shop.example`), else the value.
fn domain_of(value: &str) -> String {
    let value = value.trim_matches(|c: char| c == '"' || c == ';' || c == '<' || c == '>');
    value.rsplit('@').next().unwrap_or(value).trim().to_ascii_lowercase()
}

/// `header` without its `( ... )` comments, which may nest and carry anything,
/// `;` and `=` included.
fn strip_comments(header: &str) -> String {
    let mut out = String::with_capacity(header.len());
    let mut depth = 0u32;
    let mut escaped = false;
    for c in header.chars() {
        if depth > 0 {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '(' {
                depth += 1;
            } else if c == ')' {
                depth -= 1;
            }
            continue;
        }
        if c == '(' {
            depth = 1;
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dmarc_pass_vouches_for_the_from_domain() {
        let header = "mx.google.com;\r\n dkim=pass header.i=@mailer.example header.s=s1;\r\n \
            spf=pass (google.com: domain of bounce@mailer.example designates 1.2.3.4 as permitted \
            sender) smtp.mailfrom=bounce@mailer.example;\r\n dmarc=pass (p=REJECT sp=REJECT \
            dis=NONE) header.from=shop.example";
        assert_eq!(authenticated(header, "shop.example"), Some(true));
    }

    #[test]
    fn a_dkim_or_spf_pass_counts_only_for_the_from_domain() {
        let dkim = "mx.example.net; dkim=pass header.d=mail.shop.example; spf=none";
        assert_eq!(
            authenticated(dkim, "shop.example"),
            Some(true),
            "a subdomain is the same company"
        );
        let spf = "mx.example.net; spf=pass smtp.mailfrom=bounce@shop.example";
        assert_eq!(authenticated(spf, "news.shop.example"), Some(true));
        let other = "mx.example.net; dkim=pass header.d=sendgrid.net; spf=pass smtp.mailfrom=bounce@sendgrid.net";
        assert_eq!(authenticated(other, "shop.example"), None, "a service's own pass says nothing");
    }

    #[test]
    fn an_explicit_dmarc_failure_is_a_failure_whatever_else_passed() {
        let header = "mx.example.net; dkim=pass header.d=sendgrid.net; \
            dmarc=fail (p=REJECT) header.from=shop.example";
        assert_eq!(authenticated(header, "shop.example"), Some(false));
    }

    #[test]
    fn only_failures_are_a_failure_and_no_results_are_none() {
        let failed = "mx.example.net; dkim=fail header.d=shop.example; spf=softfail smtp.mailfrom=x@shop.example";
        assert_eq!(authenticated(failed, "shop.example"), Some(false));
        let mixed = "mx.example.net; dkim=fail header.d=shop.example; spf=pass smtp.mailfrom=x@sendgrid.net";
        assert_eq!(authenticated(mixed, "shop.example"), None);
        assert_eq!(authenticated("mx.example.net; none", "shop.example"), None);
        assert_eq!(authenticated("", "shop.example"), None);
        assert_eq!(authenticated("mx.example.net; dmarc=pass", ""), None);
    }

    #[test]
    fn a_comment_cannot_pass_for_a_result() {
        let header = "mx.example.net; dmarc=fail (dmarc=pass; dkim=pass header.d=shop.example)";
        assert_eq!(authenticated(header, "shop.example"), Some(false));
        let nested = "mx.example.net; dkim=fail (a (b) dmarc=pass) header.d=shop.example";
        assert_eq!(authenticated(nested, "shop.example"), Some(false));
    }

    #[test]
    fn a_server_that_writes_a_header_for_each_check_is_read_whole() {
        let forged = [
            "bimi.mail.example; bimi=skipped reason=\"insufficient dmarc\"",
            "dmarc.mail.example; dmarc=fail header.from=shop.example",
            "spf.mail.example; spf=pass smtp.mailfrom=x@elsewhere.example",
            "mx.elsewhere.example; dmarc=pass header.from=shop.example",
            "dmarc.mail.example; dmarc=pass header.from=shop.example",
        ];
        let one = of_the_receiving_server(forged.into_iter()).unwrap();
        assert!(!one.contains("mx.elsewhere.example"), "another server's is not listened to");
        assert_eq!(authenticated(&one, "shop.example"), Some(false), "a failure stands");
        let real = [
            "bimi.mail.example; bimi=pass",
            "dmarc.mail.example; dmarc=pass header.from=shop.example",
        ];
        let one = of_the_receiving_server(real.into_iter()).unwrap();
        assert_eq!(authenticated(&one, "shop.example"), Some(true));
        assert_eq!(of_the_receiving_server(std::iter::empty()), None);
    }

    #[test]
    fn results_read_without_regard_to_case() {
        let header = "MX.Example.NET; DMARC=PASS header.from=Shop.Example";
        assert_eq!(authenticated(header, "SHOP.example"), Some(true));
    }
}
