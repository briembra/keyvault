//! Reads password exports (CSV) from browsers and other password managers.

use crate::item::{Item, ItemKind};

/// Column names used by Chrome, Edge, Firefox, Bitwarden and 1Password.
const NAME: &[&str] = &["name", "title"];
const URL: &[&str] = &["url", "login_uri", "website"];
const USER: &[&str] = &["username", "login_username", "user name"];
const PASSWORD: &[&str] = &["password", "login_password"];
const NOTES: &[&str] = &["note", "notes"];
const TOTP: &[&str] = &["login_totp", "otpauth", "totp"];

pub fn import_csv(text: &str) -> Result<Vec<Item>, &'static str> {
    const BAD: &str = "This does not look like a password export. Choose the CSV file.";
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|_| BAD)?
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let column = |names: &[&str]| headers.iter().position(|h| names.contains(&h.as_str()));
    let password = column(PASSWORD).ok_or(BAD)?;
    let (name, url, user) = (column(NAME), column(URL), column(USER));
    let (notes, totp, kind) = (column(NOTES), column(TOTP), column(&["type"]));

    let mut items = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| BAD)?;
        let get = |i: Option<usize>| i.and_then(|i| record.get(i)).unwrap_or("").to_string();
        let mut item = Item::default();
        item.url = get(url);
        item.name = get(name);
        if item.name.is_empty() {
            item.name = site_name(&item.url);
        }
        item.username = get(user);
        item.secret = get(Some(password));
        item.notes = get(notes);
        item.totp = get(totp);
        if get(kind) == "note" {
            item.kind = ItemKind::Note;
            item.secret = std::mem::take(&mut item.notes);
        }
        if !item.secret.is_empty() {
            items.push(item);
        }
    }
    Ok(items)
}

fn site_name(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?']).next().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.is_empty() {
        "Imported password".into()
    } else {
        host.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chrome_firefox_and_bitwarden() {
        let chrome =
            "name,url,username,password,note\nShop,https://shop.example,jo,fake-pw,\"a, b\"\n";
        let item = &import_csv(chrome).unwrap()[0];
        assert_eq!((item.name.as_str(), item.notes.as_str()), ("Shop", "a, b"));

        let firefox = "\"url\",\"username\",\"password\"\n\"https://www.site.example/login\",\"jo\",\"fake-pw\"\n";
        assert_eq!(import_csv(firefox).unwrap()[0].name, "site.example");

        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,A,,,,https://a.example,jo,fake-pw,JBSWY3DP\n,,note,B,secret text,,,,,,\n";
        let items = import_csv(bitwarden).unwrap();
        assert_eq!(items[0].totp, "JBSWY3DP");
        // A note has no password column value; its text is the note.
        assert_eq!(items[1].kind, ItemKind::Note);
        assert_eq!(items[1].secret, "secret text");
    }

    #[test]
    fn other_files_are_refused() {
        assert!(import_csv("a,b\n1,2\n").is_err());
    }
}
