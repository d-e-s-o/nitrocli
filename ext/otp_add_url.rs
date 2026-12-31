// otp_add_url.rs

// Copyright (C) 2026 The Nitrocli Developers
// SPDX-License-Identifier: GPL-3.0-or-later

use std::process;

use clap::Parser as _;

// Not all helpers in the shared extension module are used by this extension.
#[allow(dead_code)]
mod ext;

const DEFAULT_SLOT: u8 = 0;
const DEFAULT_DIGITS: u8 = 6;
const DEFAULT_PERIOD: u16 = 30;

/// Add an OTP slot from an otpauth:// URI
///
/// Only keys using the SHA1 algorithm are supported.
#[derive(Debug, clap::Parser)]
#[clap(bin_name = "nitrocli otp-add-url")]
struct Args {
  /// The otpauth:// URI to add
  uri: String,
  /// The OTP slot to configure
  #[clap(long, default_value_t = DEFAULT_SLOT)]
  slot: u8,
  /// The name of the OTP slot [default: issuer from the URI, or its label]
  #[clap(long)]
  name: Option<String>,
}

fn main() -> anyhow::Result<()> {
  let args = Args::parse();
  let ctx = ext::Context::from_env()?;
  let uri = OtpUri::parse(&args.uri)?;
  let name = resolve_name(&uri, args.name)?;

  let args = otp_set_args(&uri, args.slot, &name);
  let status = ctx
    .nitrocli()
    .args(args.iter())
    .spawn_with_input(uri.secret.as_bytes())?;
  if !status.success() {
    // The invoked nitrocli has already reported the error itself.
    process::exit(status.code().unwrap_or(1));
  }
  Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OtpKind {
  Hotp,
  Totp,
}

impl OtpKind {
  fn as_str(self) -> &'static str {
    match self {
      Self::Hotp => "hotp",
      Self::Totp => "totp",
    }
  }
}

#[derive(Debug, Eq, PartialEq)]
struct Label {
  raw: String,
  issuer: Option<String>,
  account: String,
}

#[derive(Debug, Eq, PartialEq)]
struct OtpUri {
  kind: OtpKind,
  label: Label,
  issuer: Option<String>,
  secret: String,
  digits: u8,
  period: Option<u16>,
  counter: Option<u64>,
}

impl OtpUri {
  fn parse(uri: &str) -> anyhow::Result<Self> {
    let (scheme, rest) = uri
      .split_once("://")
      .ok_or_else(|| anyhow::anyhow!("Invalid OTP URI: expected an otpauth:// URI"))?;
    if !scheme.eq_ignore_ascii_case("otpauth") {
      anyhow::bail!("Unsupported URI scheme '{scheme}': expected otpauth");
    }
    if rest.contains('#') {
      anyhow::bail!("OTP URI fragments are not supported");
    }

    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (kind, raw_label) = path.split_once('/').unwrap_or((path, ""));
    let kind = if kind.eq_ignore_ascii_case("hotp") {
      OtpKind::Hotp
    } else if kind.eq_ignore_ascii_case("totp") {
      OtpKind::Totp
    } else {
      anyhow::bail!("Unsupported OTP type '{kind}': expected totp or hotp");
    };

    let label = percent_decode(raw_label, "OTP URI label")?;
    let (label_issuer, account) = match label.split_once(':') {
      Some((issuer, account)) => (
        (!issuer.is_empty()).then(|| issuer.to_owned()),
        account.trim_start_matches(' ').to_owned(),
      ),
      None => (None, label.clone()),
    };
    let label = Label {
      raw: label,
      issuer: label_issuer,
      account,
    };

    let mut secret = None;
    let mut issuer = None;
    let mut algorithm = None;
    let mut digits = None;
    let mut period = None;
    let mut counter = None;

    for parameter in query.split('&') {
      if parameter.is_empty() {
        if query.is_empty() {
          break;
        }
        anyhow::bail!("Empty OTP URI query parameter");
      }
      let (raw_name, raw_value) = parameter
        .split_once('=')
        .ok_or_else(|| anyhow::anyhow!("OTP URI parameter '{parameter}' is missing a value"))?;
      let name = percent_decode(raw_name, "OTP URI parameter name")?;
      let value = percent_decode(raw_value, &format!("OTP URI parameter '{name}'"))?;
      match name.to_ascii_lowercase().as_str() {
        "secret" => set_parameter(&mut secret, "secret", value)?,
        "issuer" => set_parameter(&mut issuer, "issuer", value)?,
        "algorithm" => {
          if !value.eq_ignore_ascii_case("SHA1") {
            anyhow::bail!("Unsupported OTP algorithm '{value}': only SHA1 is supported");
          }
          set_parameter(&mut algorithm, "algorithm", value)?;
        }
        "digits" => set_parameter(&mut digits, "digits", parse_digits(&value)?)?,
        "period" => set_parameter(&mut period, "period", parse_period(&value)?)?,
        "counter" => set_parameter(&mut counter, "counter", parse_counter(&value)?)?,
        _ => anyhow::bail!("Unsupported OTP URI parameter '{name}'"),
      }
    }

    let secret =
      secret.ok_or_else(|| anyhow::anyhow!("Missing required OTP URI parameter 'secret'"))?;
    let secret = normalize_secret(&secret)?;
    let digits = digits.unwrap_or(DEFAULT_DIGITS);
    let (period, counter) = match kind {
      OtpKind::Totp => {
        if counter.is_some() {
          anyhow::bail!("The 'counter' parameter is only valid for HOTP OTP URIs");
        }
        (Some(period.unwrap_or(DEFAULT_PERIOD)), None)
      }
      OtpKind::Hotp => {
        if period.is_some() {
          anyhow::bail!("The 'period' parameter is only valid for TOTP OTP URIs");
        }
        let counter =
          counter.ok_or_else(|| anyhow::anyhow!("HOTP OTP URIs require a 'counter' parameter"))?;
        (None, Some(counter))
      }
    };
    Ok(Self {
      kind,
      label,
      issuer,
      secret,
      digits,
      period,
      counter,
    })
  }

  fn default_name(&self) -> Option<&str> {
    [
      self.issuer.as_deref(),
      self.label.issuer.as_deref(),
      Some(self.label.account.as_str()),
      Some(self.label.raw.as_str()),
    ]
    .into_iter()
    .flatten()
    .find(|name| !name.is_empty())
  }
}

fn set_parameter<T>(slot: &mut Option<T>, name: &str, value: T) -> anyhow::Result<()> {
  if slot.is_some() {
    anyhow::bail!("Duplicate OTP URI parameter '{name}'");
  }
  *slot = Some(value);
  Ok(())
}

fn parse_digits(value: &str) -> anyhow::Result<u8> {
  match value.parse::<u8>() {
    Ok(6) => Ok(6),
    Ok(8) => Ok(8),
    _ => anyhow::bail!("Unsupported OTP digits value '{value}': expected 6 or 8"),
  }
}

fn parse_period(value: &str) -> anyhow::Result<u16> {
  match value.parse::<u16>() {
    Ok(period) if period > 0 => Ok(period),
    _ => anyhow::bail!("Invalid OTP period '{value}': expected 1 to 65535 seconds"),
  }
}

fn parse_counter(value: &str) -> anyhow::Result<u64> {
  value
    .parse()
    .map_err(|_| anyhow::anyhow!("Invalid OTP counter '{value}': expected a non-negative integer"))
}

fn normalize_secret(secret: &str) -> anyhow::Result<String> {
  let secret: String = secret
    .chars()
    .filter(|character| !character.is_ascii_whitespace())
    .collect();
  let secret = secret.trim_end_matches('=').to_ascii_lowercase();
  if secret.is_empty() {
    anyhow::bail!("The OTP secret must not be empty");
  }
  base32::RFC4648_LOWER_NOPAD
    .decode(&secret)
    .map_err(|err| anyhow::anyhow!("Invalid base32 OTP secret: {err}"))?;
  Ok(secret)
}

fn resolve_name(uri: &OtpUri, name: Option<String>) -> anyhow::Result<String> {
  let name = match name {
    Some(name) => name,
    None => uri
      .default_name()
      .ok_or_else(|| anyhow::anyhow!("The OTP URI contains no label or issuer; specify --name"))?
      .to_owned(),
  };
  if name.is_empty() {
    anyhow::bail!("The OTP slot name must not be empty");
  }
  Ok(name)
}

fn otp_set_args(uri: &OtpUri, slot: u8, name: &str) -> Vec<String> {
  let mut args = vec![
    "otp".to_owned(),
    "set".to_owned(),
    "--algorithm".to_owned(),
    uri.kind.as_str().to_owned(),
    "--digits".to_owned(),
    uri.digits.to_string(),
    "--format".to_owned(),
    "base32".to_owned(),
  ];
  match uri.kind {
    OtpKind::Totp => {
      args.push("--time-window".to_owned());
      args.push(uri.period.unwrap_or(DEFAULT_PERIOD).to_string());
    }
    OtpKind::Hotp => {
      args.push("--counter".to_owned());
      args.push(uri.counter.unwrap_or(0).to_string());
    }
  }
  args.push(slot.to_string());
  args.push(name.to_owned());
  // Read the secret from standard input to keep it out of the process list.
  args.push("-".to_owned());
  args
}

fn percent_decode(encoded: &str, what: &str) -> anyhow::Result<String> {
  fn hex(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
  }

  let bytes = encoded.as_bytes();
  let mut decoded = Vec::with_capacity(bytes.len());
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'%' {
      let high = bytes.get(index + 1).copied().and_then(hex);
      let low = bytes.get(index + 2).copied().and_then(hex);
      let (Some(high), Some(low)) = (high, low) else {
        anyhow::bail!("Invalid percent-encoding in {what}: '{encoded}'");
      };
      decoded.push((high << 4) | low);
      index += 3;
    } else {
      decoded.push(bytes[index]);
      index += 1;
    }
  }
  String::from_utf8(decoded)
    .map_err(|_| anyhow::anyhow!("{what} is not valid UTF-8 after percent-decoding"))
}

#[cfg(test)]
#[rustfmt::skip]
mod tests {
  use clap::Parser as _;

  use super::*;

  fn parse(uri: &str) -> OtpUri { OtpUri::parse(uri).unwrap() }
  fn parse_err(uri: &str) -> String { OtpUri::parse(uri).unwrap_err().to_string() }
  fn name_err(uri: &OtpUri, name: Option<&str>) -> String { resolve_name(uri, name.map(str::to_owned)).unwrap_err().to_string() }
  fn cli(args: &[&str]) -> Result<Args, clap::Error> { Args::try_parse_from(args.iter().copied()) }

  #[test]
  fn totp_uri() {
    let uri = parse("otpauth://totp/Example:alice@google.com?secret=JBSWY3DPEHPK3PXP");
    assert_eq!((uri.kind, uri.secret.as_str(), uri.digits, uri.period, uri.counter), (OtpKind::Totp, "jbswy3dpehpk3pxp", 6, Some(30), None));
    assert_eq!((uri.label.raw.as_str(), uri.label.issuer.as_deref(), uri.label.account.as_str()), ("Example:alice@google.com", Some("Example"), "alice@google.com"));
    assert_eq!((uri.issuer.as_deref(), uri.default_name()), (None, Some("Example")));

    let uri = parse("otpauth://totp/ACME%20Co:john.doe@email.com?secret=HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ&issuer=ACME%20Co&algorithm=SHA1&digits=8&period=60");
    assert_eq!((uri.kind, uri.secret.as_str(), uri.digits, uri.period, uri.counter), (OtpKind::Totp, "hxdmvjecjjwsrb3hwizr4ifugftmxboz", 8, Some(60), None));
    assert_eq!((uri.label.raw.as_str(), uri.label.issuer.as_deref(), uri.label.account.as_str()), ("ACME Co:john.doe@email.com", Some("ACME Co"), "john.doe@email.com"));
    assert_eq!((uri.issuer.as_deref(), uri.default_name()), (Some("ACME Co"), Some("ACME Co")));
  }

  #[test]
  fn hotp_uri() {
    let uri = parse("otpauth://hotp/Example:alice@google.com?secret=JBSWY3DPEHPK3PXP&issuer=Example&digits=8&counter=42");
    assert_eq!((uri.kind, uri.digits, uri.period, uri.counter, uri.default_name()), (OtpKind::Hotp, 8, None, Some(42), Some("Example")));
  }

  #[test]
  fn labels_and_encoding() {
    let uri = parse("OTPAUTH://TOTP/Big%20Corporation%3A%20alice%40bigco.com?SECRET=jbsw%20y3dp%20ehpk%203pxp&ISSUER=Big+Corp&Algorithm=sha1&DIGITS=8&PERIOD=60");
    assert_eq!((uri.label.raw.as_str(), uri.label.issuer.as_deref(), uri.label.account.as_str()), ("Big Corporation: alice@bigco.com", Some("Big Corporation"), "alice@bigco.com"));
    assert_eq!((uri.issuer.as_deref(), uri.default_name(), uri.secret.as_str()), (Some("Big+Corp"), Some("Big+Corp"), "jbswy3dpehpk3pxp"));

    let uri = parse("otpauth://totp/alice?secret=JBSWY3DPEHPK3PXP");
    assert_eq!((uri.label.issuer.as_deref(), uri.label.account.as_str(), uri.default_name()), (None, "alice", Some("alice")));

    let uri = parse("otpauth://totp/?secret=mzxw6ytboi%3D%3D%3D%3D%3D%3D&issuer=Example");
    assert_eq!((uri.label.raw.as_str(), uri.default_name(), uri.secret.as_str()), ("", Some("Example"), "mzxw6ytboi"));

    let uri = parse("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&issuer=");
    assert_eq!((uri.issuer.as_deref(), uri.default_name()), (Some(""), Some("Example")));
  }

  #[test]
  fn invalid_uris() {
    let cases = [
      ("not-a-uri", "Invalid OTP URI: expected an otpauth:// URI"),
      ("https://totp/Example?secret=JBSWY3DPEHPK3PXP", "Unsupported URI scheme 'https': expected otpauth"),
      ("otpauth://steam/Example?secret=JBSWY3DPEHPK3PXP", "Unsupported OTP type 'steam': expected totp or hotp"),
      ("otpauth://totp/Example", "Missing required OTP URI parameter 'secret'"),
      ("otpauth://totp/Example?secret=", "The OTP secret must not be empty"),
      ("otpauth://totp/Example?secret=ABC", "Invalid base32 OTP secret: invalid length"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&algorithm=SHA256", "Unsupported OTP algorithm 'SHA256': only SHA1 is supported"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&digits=7", "Unsupported OTP digits value '7': expected 6 or 8"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&period=0", "Invalid OTP period '0': expected 1 to 65535 seconds"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&period=65536", "Invalid OTP period '65536': expected 1 to 65535 seconds"),
      ("otpauth://hotp/Example?secret=JBSWY3DPEHPK3PXP", "HOTP OTP URIs require a 'counter' parameter"),
      ("otpauth://hotp/Example?secret=JBSWY3DPEHPK3PXP&counter=-1", "Invalid OTP counter '-1': expected a non-negative integer"),
      ("otpauth://hotp/Example?secret=JBSWY3DPEHPK3PXP&counter=1&period=30", "The 'period' parameter is only valid for TOTP OTP URIs"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&counter=1", "The 'counter' parameter is only valid for HOTP OTP URIs"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&foo=bar", "Unsupported OTP URI parameter 'foo'"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&secret=JBSWY3DPEHPK3PXP", "Duplicate OTP URI parameter 'secret'"),
      ("otpauth://totp/Example?secret", "OTP URI parameter 'secret' is missing a value"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&", "Empty OTP URI query parameter"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP#fragment", "OTP URI fragments are not supported"),
      ("otpauth://totp/Exam%ZZple?secret=JBSWY3DPEHPK3PXP", "Invalid percent-encoding in OTP URI label: 'Exam%ZZple'"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&issuer=%FF", "OTP URI parameter 'issuer' is not valid UTF-8 after percent-decoding"),
      ("otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP&issuer=%2", "Invalid percent-encoding in OTP URI parameter 'issuer': '%2'"),
    ];
    for (uri, expected) in cases {
      assert_eq!(parse_err(uri), expected, "{uri}");
    }
  }

  #[test]
  fn name_and_slot_arguments() {
    let uri = parse("otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP");
    assert_eq!(resolve_name(&uri, None).unwrap(), "Example");
    assert_eq!(resolve_name(&uri, Some("my-slot".to_owned())).unwrap(), "my-slot");
    assert_eq!(name_err(&uri, Some("")), "The OTP slot name must not be empty");

    let uri = parse("otpauth://totp/?secret=JBSWY3DPEHPK3PXP");
    assert_eq!(name_err(&uri, None), "The OTP URI contains no label or issuer; specify --name");
    assert_eq!(resolve_name(&uri, Some("slot".to_owned())).unwrap(), "slot");

    let args = cli(&["nitrocli otp-add-url", "uri"]).unwrap();
    assert_eq!((args.slot, args.name), (0, None));
    let args = cli(&["nitrocli otp-add-url", "uri", "--slot", "2", "--name", "my-slot"]).unwrap();
    assert_eq!((args.slot, args.name.as_deref()), (2, Some("my-slot")));
    assert!(cli(&["nitrocli otp-add-url", "uri", "--slot", "256"]).is_err());
  }

  #[test]
  fn otp_set_arguments() {
    let uri = parse("otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP&digits=8&period=60");
    assert_eq!(otp_set_args(&uri, 2, "my-slot").join(" "), "otp set --algorithm totp --digits 8 --format base32 --time-window 60 2 my-slot -");
    let uri = parse("otpauth://hotp/Example:alice?secret=JBSWY3DPEHPK3PXP&counter=42");
    assert_eq!(otp_set_args(&uri, 1, "my-slot").join(" "), "otp set --algorithm hotp --digits 6 --format base32 --counter 42 1 my-slot -");
  }
}
