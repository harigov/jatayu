use super::fixtures::*;

// What the receiving server found about a sender is kept on the message when
// its headers arrive, and survives the bodies pass rewriting the row.

fn raw_with(message_id: &str, from: &str, results: &str) -> Vec<u8> {
    format!(
        "{results}\
         Message-ID: <{message_id}>\r\n\
         From: {from}\r\n\
         To: me@example.com\r\n\
         Subject: This week\r\n\
         Date: 01 Jan 2024 09:00:00 +0000\r\n\
         Content-Type: text/plain\r\n\r\n\
         Hello.\r\n"
    )
    .into_bytes()
}

fn stored(env: &TestEnv, message_id: &str) -> jatayu_core::mail::Message {
    env.vault
        .message_by_message_id_header(env.account_id, message_id)
        .unwrap()
        .unwrap_or_else(|| panic!("{message_id} stored"))
}

#[tokio::test]
async fn the_servers_finding_about_the_sender_is_kept_on_the_message() {
    let env = TestEnv::new();
    let server = plain_server();
    let passed = "Authentication-Results: mx.example.net; dmarc=pass header.from=shop.example\r\n";
    let failed = "Authentication-Results: mx.example.net; dmarc=fail header.from=shop.example\r\n";
    let other = "Authentication-Results: mx.example.net; spf=pass smtp.mailfrom=x@sendgrid.net\r\n";
    {
        let mut s = server.lock().unwrap();
        for (message_id, from, results) in [
            ("pass@shop.example", "news@shop.example", passed),
            ("fail@shop.example", "news@shop.example", failed),
            ("other@shop.example", "news@shop.example", other),
            ("none@shop.example", "news@shop.example", ""),
        ] {
            s.append("INBOX", raw_with(message_id, from, results), flags_seen(), None);
        }
    }
    let mut session = FakeMailSession::new(server);
    env.sync(&mut session).await;

    let pass = stored(&env, "pass@shop.example");
    assert!(!crate::mail::sync::ingest::is_pending(&pass.pack), "the bodies pass has been");
    assert_eq!(pass.authenticated, Some(true));
    assert_eq!(stored(&env, "fail@shop.example").authenticated, Some(false));
    assert_eq!(stored(&env, "other@shop.example").authenticated, None, "another domain's pass");
    assert_eq!(stored(&env, "none@shop.example").authenticated, None, "no header, no finding");
}
