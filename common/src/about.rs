//! Who makes YRust, and where its problem reports go.

pub const AUTHOR: &str = "Yogesh SN";
pub const SITE: &str = "https://yogeshsn.com.np";
pub const EMAIL: &str = "yogeshsn1012@gmail.com";
/// The project YRust is a fork of.
pub const WINRUST: &str = "https://github.com/HuhDept/WinRust";

/// Windows starts no address longer than about 2,000 characters.
const MAX_URL: usize = 1_900;

/// A `mailto:` address with the subject and text filled in. A long description is cut; the footer (versions) is always whole.
pub fn mail_url(subject: &str, description: &str, footer: &str) -> String {
    // "+" is a space only in web addresses; mail programs show it
    let enc = |s: &str| crate::store::url_encode(s).replace('+', "%20");
    let tail = enc(footer);
    let mut url = format!("mailto:{EMAIL}?subject={}&body=", enc(&subject.chars().take(60).collect::<String>()));
    let mut buf = [0u8; 4];
    for c in description.chars() {
        let part = enc(c.encode_utf8(&mut buf));
        if url.len() + part.len() + tail.len() > MAX_URL {
            break;
        }
        url.push_str(&part);
    }
    url + &tail
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_addresses_are_encoded_and_never_too_long() {
        assert_eq!(mail_url("Bug: a+b", "x & y", "\nv1"), format!("mailto:{EMAIL}?subject=Bug%3A%20a%2Bb&body=x%20%26%20y%0Av1"));
        let long = mail_url(&"पौष".repeat(50), &"पौष ".repeat(2_000), "\nv1");
        assert!(long.len() <= MAX_URL && long.ends_with("%0Av1"), "{}", long.len());
    }
}
