//! E-mails : POP Roblox n'en envoie aucun (outil perso, tout en local, BRIEF §5).
//! Les appelants hérités de POP Roblox (invitation, réinitialisation) voient « non configuré » et affichent le lien
//! à copier, comme POP Roblox sans SMTP.

/// Toujours faux : aucun serveur d'e-mail.
pub fn configured() -> bool {
    false
}

/// Adresse locale de POP Roblox, pour les liens affichés (invitation, page publique).
pub fn public_url() -> String {
    std::env::var("POP_PUBLIC_URL")
        .unwrap_or_else(|_| format!("http://127.0.0.1:{}", crate::PORT_DEFAUT))
        .trim_end_matches('/')
        .to_string()
}

/// N'envoie rien : renvoie une erreur, que les appelants traitent comme « e-mail non parti ».
pub async fn send(_to: &str, _subject: &str, _body: &str) -> anyhow::Result<()> {
    anyhow::bail!("POP Roblox n'envoie pas d'e-mails")
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn aucun_email() {
        assert!(!super::configured());
        assert!(super::send("a@b.c", "s", "b").await.is_err());
        assert!(super::public_url().starts_with("http://127.0.0.1:"));
    }
}
