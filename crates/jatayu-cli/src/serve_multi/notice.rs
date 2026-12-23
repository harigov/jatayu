//! Mail for the restart notice.

use super::*;

// ---- mail for the restart notice ------------------------------------------------

/// Sends the restart notice by the administrator's mail relay. The message is
/// built here by hand, from a fixed title and sentence and two addresses that
/// were checked for line breaks where they were made, so nothing a person
/// typed can reach a header.
pub(super) struct SmtpRelay(pub(super) EmailConfig);

/// What goes on the wire for one notice, as `jatayu_mail` wants it. `Err`
/// for anything that could break a header apart.
pub(super) fn relay_message(
    from: &str,
    to: &str,
    subject: &str,
    body: &str,
    at: jiff::Timestamp,
    unique: &str,
) -> std::result::Result<jatayu_mail::compose::Built, String> {
    // Nothing that could start a header of its own, or an address list.
    if [from, to, subject].iter().any(|s| s.chars().any(char::is_control)) {
        return Err("an address or subject has a line break in it".into());
    }
    if to.chars().any(|c| c.is_whitespace() || "<>,;\"".contains(c)) {
        return Err("that is not one address".into());
    }
    // `Name <address>`, or a bare address.
    let sender = match (from.rfind('<'), from.rfind('>')) {
        (Some(open), Some(close)) if open < close => from[open + 1..close].trim(),
        _ => from.trim(),
    };
    let domain = sender.rsplit_once('@').map(|(_, d)| d).filter(|d| !d.is_empty());
    let (Some(domain), true) = (domain, to.contains('@')) else {
        return Err("the relay's sender or the recipient is not an address".into());
    };
    let date = at.strftime("%a, %d %b %Y %H:%M:%S +0000");
    let raw = format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nDate: {date}\r\n\
         Message-ID: <{unique}@{domain}>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n\
         {body}\r\n"
    );
    Ok(jatayu_mail::compose::Built {
        raw: raw.into_bytes(),
        message_id: format!("<{unique}@{domain}>"),
        envelope_from: sender.to_string(),
        envelope_to: vec![to.to_string()],
    })
}

impl EmailChannel for SmtpRelay {
    fn send(
        &self,
        to: &str,
        subject: &str,
        body: &str,
    ) -> BoxFuture<std::result::Result<(), String>> {
        let config = self.0.clone();
        let built = relay_message(
            &config.from,
            to,
            subject,
            body,
            jiff::Timestamp::now(),
            &UserId::new().as_uuid().simple().to_string(),
        );
        Box::pin(async move {
            let built = built?;
            if config.user.is_empty() {
                return Err("the relay needs a user name".to_string());
            }
            let security = if config.tls.eq_ignore_ascii_case("tls") {
                jatayu_mail::imap::Security::Tls
            } else {
                jatayu_mail::imap::Security::StartTls
            };
            let credential = jatayu_mail::session::Credential::Password {
                user: config.user.clone(),
                pass: config.password.clone().into(),
            };
            let transport =
                jatayu_mail::smtp::connect(&config.host, config.port, security, &credential)
                    .await
                    .map_err(|e| e.to_string())?;
            transport.send(&built).await.map(|_| ()).map_err(|e| e.to_string())
        })
    }
}
