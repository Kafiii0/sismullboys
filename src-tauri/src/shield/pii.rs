use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct OcrWordBox {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone)]
pub struct OcrLineBox {
    pub text: String,
    pub words: Vec<OcrWordBox>,
}

#[derive(Debug, Clone)]
pub struct SensitiveMatch {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub tag: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct PiiScanOptions {
    pub guard_personal_address: bool,
    pub guard_academic_data: bool,
    pub guard_financial_amounts: bool,
    pub custom_keywords: Vec<String>,
}

struct Patterns {
    email: Regex,
    email_fuzzy_domain: Regex,
    phone_id: Regex,
    api_token: Regex,
    jwt: Regex,
    hex_secret: Regex,
    credit_card: Regex,
    nik_id: Regex,
    npwp_id: Regex,
    password_bullets: Regex,
    sensitive_label: Regex,
    personal_info_label: Regex,
    address_id: Regex,
    rt_rw: Regex,
    postal_code_ctx: Regex,
    academic_id_label: Regex,
    academic_id_digits: Regex,
    telkom_nim: Regex,
    grade_value_ctx: Regex,
    iban_or_acct_ctx: Regex,
    ipv4_private_or_public: Regex,
    db_conn_string: Regex,
    env_secret_assign: Regex,
    url_secret_param: Regex,
    pem_private_key: Regex,
    crypto_wallet: Regex,
    otp_digits: Regex,
    currency_amount: Regex,
}

fn patterns() -> &'static Patterns {
    static PATS: OnceLock<Patterns> = OnceLock::new();
    PATS.get_or_init(|| Patterns {
        // Strict email
        email: Regex::new(r"(?i)\b[a-z0-9._%+\-]{1,64}\s*@\s*[a-z0-9.\-]+\s*\.\s*[a-z]{2,10}\b").unwrap(),
        // Fuzzy email catch for tiny dark-mode fonts
        email_fuzzy_domain: Regex::new(r"(?i)\b[a-z0-9._%+\-]{3,}[@©®0q]?(?:gmail|yahoo|outlook|hotmail|icloud|protonmail|proton|telkomuniversity|student\.telkomuniversity)\s*\.?\s*(?:com|co\.id|ac\.id|id|me|net|org)\b").unwrap(),
        // Indonesian phone numbers
        phone_id: Regex::new(r"(?:\+62|62|0)8[1-9][0-9\-\s]{7,13}\b").unwrap(),
        // High-confidence API keys & tokens
        api_token: Regex::new(r"\b(?:ghp_[A-Za-z0-9]{20,}|gho_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-proj-[A-Za-z0-9\-_]{20,}|sk-ant-[A-Za-z0-9\-_]{20,}|sk-[A-Za-z0-9\-_]{20,}|sk_live_[A-Za-z0-9]{16,}|pk_live_[A-Za-z0-9]{16,}|rk_live_[A-Za-z0-9]{16,}|whsec_[A-Za-z0-9]{16,}|vcp_[A-Za-z0-9]{16,}|AIza[0-9A-Za-z\-_]{30,}|AKIA[0-9A-Z]{16}|xox[baprs]-[0-9A-Za-z\-]{16,}|sq0[a-z]{3}-[0-9A-Za-z\-_]{20,}|hf_[A-Za-z0-9]{20,}|\d{8,11}:AA[A-Za-z0-9_\-]{25,})\b|discord(?:app)?\.com/api/webhooks/\d+/[A-Za-z0-9_\-]+").unwrap(),
        // JWT tokens
        jwt: Regex::new(r"\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}(?:\.[A-Za-z0-9_\-]*)?\b").unwrap(),
        // Long hex secrets
        hex_secret: Regex::new(r"\b[a-fA-F0-9]{32,64}\b").unwrap(),
        // Credit card (Luhn checked)
        credit_card: Regex::new(r"\b(?:\d[ \-]?){13,19}\b").unwrap(),
        // Indonesian 16-digit NIK
        nik_id: Regex::new(r"\b(?:1[1-9]|2[1]|3[1-6]|5[1-3]|6[1-5]|7[1-6]|8[1-2]|9[1-4])\d{14}\b").unwrap(),
        // Indonesian NPWP
        npwp_id: Regex::new(r"\b\d{2}\.\d{3}\.\d{3}\.\d-\d{3}\.\d{3}\b").unwrap(),
        // Password mask bullets
        password_bullets: Regex::new(r"[•●\*▪]{5,}").unwrap(),
        // Context-aware secret field labels
        sensitive_label: Regex::new(r"(?i)\b(?:password|kata\s+sandi|sandi|passcode|api[\s_\-]?key|secret[\s_\-]?key|access[\s_\-]?token|auth[\s_\-]?token|bearer|otp|cvv|cvc|no\.?\s*rekening|rekening|pin)\s*[:=]?\s*$").unwrap(),
        // Personal identity & address labels (Alamat, Domisili, TTL, Tanggal Lahir, Ibu Kandung, No. KK, BPJS)
        personal_info_label: Regex::new(r"(?i)\b(?:alamat|domisili|tempat\s+tinggal|ttl|tanggal\s+lahir|tempat.*lahir|ibu\s+kandung|no\.?\s*kk|kartu\s+keluarga|bpjs|no\.?\s*ktp|ktp|no\.?\s*hp|no\.?\s*telp|whatsapp)\s*[:=]?\s*$").unwrap(),
        // Indonesian street/residential address patterns (Jl., Jalan, Gg., Komp., Perum., Blok, Kel., Kec.)
        address_id: Regex::new(r"(?i)\b(?:jl\.?|jalan|gg\.?|gang|komp\.?|komplek|perum\.?|perumahan|kav\.?|kavling|cluster|blok\s+[a-z0-9]|kel\.?|kelurahan|kec\.?|kecamatan|kab\.?|kabupaten)\s+[a-z0-9]").unwrap(),
        // RT/RW pattern (e.g. RT 01/RW 02, RT.003 RW.005)
        rt_rw: Regex::new(r"(?i)\brt\.?\s*\d{1,3}\s*[/\-]?\s*rw\.?\s*\d{1,3}\b").unwrap(),
        // Postal code with context
        postal_code_ctx: Regex::new(r"(?i)\bkode\s*pos\s*[:=]?\s*\d{5}\b").unwrap(),
        // Academic identity labels (NIM, NPM, NIP, NIDN, NUPTK, Kunci Jawaban)
        academic_id_label: Regex::new(r"(?i)\b(?:nim|npm|nip|nidn|nuptk|nrp|ipk|ips|nilai\s+akhir|kunci\s+jawaban|answer\s+key)\s*[:=]?\s*$").unwrap(),
        // Academic ID digits (8 to 18 digits when near NIM/NIP/NIDN context)
        academic_id_digits: Regex::new(r"\b\d{8,18}\b").unwrap(),
        // Indonesian university NIM pattern (e.g. Telkom Univ 10-12 digit NIM like 103032500099 or 1301210xxx)
        telkom_nim: Regex::new(r"\b(?:1030|1301|1302|1303|1101|1102|1201|1202|1401|1501|1601|2301)\d{6,8}\b").unwrap(),
        // Grade/IPK values (e.g. 3.85, 92.5, A, AB, BC, E) when near grade context
        grade_value_ctx: Regex::new(r"\b(?:[0-4]\.[0-9]{1,2}|100|\d{1,2}\.\d{1,2})\b").unwrap(),
        // Account number digits
        iban_or_acct_ctx: Regex::new(r"\b\d{10,16}\b").unwrap(),
        // IP address
        ipv4_private_or_public: Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").unwrap(),
        // Database connection strings
        db_conn_string: Regex::new(r"(?i)\b(?:postgres(?:ql)?|mongodb(?:\+srv)?|mysql|redis|rediss|amqp|amqps)://[^\s]+").unwrap(),
        // Sensitive .env variable assignments
        env_secret_assign: Regex::new(r"(?i)\b(?:DATABASE_URL|POSTGRES_[A-Z_]*|REDIS_[A-Z_]*|MONGO_[A-Z_]*|SUPABASE_[A-Z_]*|FIREBASE_[A-Z_]*|VERCEL_[A-Z_]*|AWS_SECRET[A-Z_]*|AWS_ACCESS[A-Z_]*|STRIPE_[A-Z_]*|JWT_SECRET|NEXTAUTH_SECRET|AUTH_SECRET|CLIENT_SECRET|PRIVATE_KEY|SECRET_KEY|API_KEY|ACCESS_TOKEN|OPENAI_API_KEY|GEMINI_API_KEY|ANTHROPIC_API_KEY)\s*=\s*\S+").unwrap(),
        // Sensitive URL query params
        url_secret_param: Regex::new(r"(?i)[?&](?:token|access_token|refresh_token|api_key|apikey|secret|auth|password|code|key)=[^&\s]{4,}").unwrap(),
        // PEM Private Key
        pem_private_key: Regex::new(r"-----\s*BEGIN\s+[A-Z ]*PRIVATE\s+KEY\s*-----").unwrap(),
        // Crypto Wallets
        crypto_wallet: Regex::new(r"\b(?:0x[a-fA-F0-9]{40}|bc1[a-z0-9]{25,59})\b").unwrap(),
        // 4-8 digit OTP
        otp_digits: Regex::new(r"\b\d{4,8}\b").unwrap(),
        // Financial amounts
        currency_amount: Regex::new(r"(?i)(?:rp\.?\s*|idr\s*|\$\s*)\d[\d.,]{2,}").unwrap(),
    })
}

fn luhn_valid(s: &str) -> bool {
    let digits: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    if digits.len() < 13 || digits.len() > 19 {
        return false;
    }
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    let mut sum = 0u32;
    let mut double = false;
    for &d in digits.iter().rev() {
        let mut val = d;
        if double {
            val *= 2;
            if val > 9 {
                val -= 9;
            }
        }
        sum += val;
        double = !double;
    }
    sum % 10 == 0
}

fn is_likely_hex_secret(s: &str) -> bool {
    let has_digit = s.chars().any(|c| c.is_ascii_digit());
    let has_alpha = s.chars().any(|c| c.is_ascii_alphabetic());
    has_digit && has_alpha
}

fn union_boxes(words: &[OcrWordBox], pad_x: i32, pad_y: i32) -> (i32, i32, i32, i32) {
    let min_x = words.iter().map(|w| w.x).min().unwrap_or(0) - pad_x;
    let min_y = words.iter().map(|w| w.y).min().unwrap_or(0) - pad_y;
    let max_x = words.iter().map(|w| w.x + w.w).max().unwrap_or(0) + pad_x;
    let max_y = words.iter().map(|w| w.y + w.h).max().unwrap_or(0) + pad_y;
    (min_x.max(0), min_y.max(0), (max_x - min_x).max(1), (max_y - min_y).max(1))
}

/// High-accuracy PII, Address, Academic (Lecturer), Developer Secrets & Custom Keyword scanner.
pub fn detect_sensitive_regions(
    lines: &[OcrLineBox],
    screen_w: i32,
    screen_h: i32,
    opts: &PiiScanOptions,
) -> Vec<SensitiveMatch> {
    let pats = patterns();
    let mut results: Vec<SensitiveMatch> = Vec::new();
    let custom_lower: Vec<String> = opts
        .custom_keywords
        .iter()
        .map(|k| k.trim().to_lowercase())
        .filter(|k| k.len() >= 2)
        .collect();

    for line in lines {
        if line.words.is_empty() {
            continue;
        }
        let line_lower = line.text.to_lowercase();
        let has_bank_ctx = line_lower.contains("rekening")
            || line_lower.contains("bca")
            || line_lower.contains("mandiri")
            || line_lower.contains("bni")
            || line_lower.contains("bri")
            || line_lower.contains("iban")
            || line_lower.contains("account");
        let has_otp_ctx = line_lower.contains("otp")
            || line_lower.contains("verifikasi")
            || line_lower.contains("verification")
            || line_lower.contains("2fa")
            || line_lower.contains("jangan bagikan")
            || line_lower.contains("security code");
        let has_finance_ctx = line_lower.contains("saldo")
            || line_lower.contains("balance")
            || line_lower.contains("revenue")
            || line_lower.contains("pendapatan")
            || line_lower.contains("gaji")
            || line_lower.contains("salary")
            || line_lower.contains("tunjangan")
            || line_lower.contains("honor")
            || line_lower.contains("mutasi")
            || line_lower.contains("total");
        let has_academic_id_ctx = line_lower.contains("nim")
            || line_lower.contains("npm")
            || line_lower.contains("nip")
            || line_lower.contains("nidn")
            || line_lower.contains("nuptk")
            || line_lower.contains("nrp");
        let has_grade_ctx = line_lower.contains("ipk")
            || line_lower.contains("ips")
            || line_lower.contains("nilai")
            || line_lower.contains("transkrip")
            || line_lower.contains("uts")
            || line_lower.contains("uas")
            || line_lower.contains("remedial");
        let has_secret_ctx = line_lower.contains("password")
            || line_lower.contains("sandi")
            || line_lower.contains("secret")
            || line_lower.contains("api_key")
            || line_lower.contains("apikey")
            || line_lower.contains("token")
            || line_lower.contains("bearer")
            || line_lower.contains("cvv");

        // Whole-line critical dev secrets
        if pats.pem_private_key.is_match(&line.text)
            || pats.env_secret_assign.is_match(&line.text)
            || pats.db_conn_string.is_match(&line.text)
        {
            let (x, y, w, h) = union_boxes(&line.words, 8, 5);
            results.push(SensitiveMatch {
                x,
                y,
                w: w.min(screen_w - x),
                h: h.min(screen_h - y),
                tag: "ENV / SECRET",
            });
            continue;
        }

        // Whole-line Indonesian Residential Address (Jl., Jalan, Gg., Perum., Komp., RT/RW, Kode Pos)
        if opts.guard_personal_address
            && (pats.address_id.is_match(&line.text)
                || pats.rt_rw.is_match(&line.text)
                || pats.postal_code_ctx.is_match(&line.text))
        {
            let (x, y, w, h) = union_boxes(&line.words, 8, 5);
            results.push(SensitiveMatch {
                x,
                y,
                w: w.min(screen_w - x),
                h: h.min(screen_h - y),
                tag: "ALAMAT PRIVAT",
            });
            continue;
        }

        // Custom user blacklist keywords
        if !custom_lower.is_empty() {
            for kw in &custom_lower {
                if line_lower.contains(kw.as_str()) {
                    let matched_words: Vec<OcrWordBox> = line
                        .words
                        .iter()
                        .filter(|w| {
                            let wl = w.text.to_lowercase();
                            kw.split_whitespace()
                                .any(|part| !part.is_empty() && wl.contains(part))
                        })
                        .cloned()
                        .collect();
                    let target_words = if matched_words.is_empty() {
                        &line.words[..]
                    } else {
                        &matched_words[..]
                    };
                    let (x, y, w, h) = union_boxes(target_words, 8, 5);
                    results.push(SensitiveMatch {
                        x,
                        y,
                        w: w.min(screen_w - x),
                        h: h.min(screen_h - y),
                        tag: "CUSTOM",
                    });
                }
            }
        }

        // 1. Per-word surgical matching
        let mut label_trigger_idx: Option<usize> = None;
        let mut label_trigger_tag: &'static str = "KREDENSIAL";

        for (idx, word) in line.words.iter().enumerate() {
            let t = word.text.trim();
            if t.is_empty() {
                continue;
            }

            let mut matched_tag: Option<&'static str> = None;

            if pats.email.is_match(t) || pats.email_fuzzy_domain.is_match(t) {
                matched_tag = Some("EMAIL");
            } else if pats.api_token.is_match(t) || pats.jwt.is_match(t) {
                matched_tag = Some("API TOKEN");
            } else if pats.url_secret_param.is_match(t) {
                matched_tag = Some("URL SECRET");
            } else if pats.crypto_wallet.is_match(t) {
                matched_tag = Some("CRYPTO WALLET");
            } else if pats.password_bullets.is_match(t) {
                matched_tag = Some("PASSWORD");
            } else if pats.hex_secret.is_match(t) && is_likely_hex_secret(t) {
                matched_tag = Some("SECRET KEY");
            } else if opts.guard_personal_address && pats.nik_id.is_match(t) {
                matched_tag = Some("NIK");
            } else if opts.guard_personal_address && pats.npwp_id.is_match(t) {
                matched_tag = Some("NPWP");
            } else if opts.guard_academic_data && pats.telkom_nim.is_match(t) {
                matched_tag = Some("NIM");
            } else if opts.guard_academic_data && has_academic_id_ctx && pats.academic_id_digits.is_match(t) {
                matched_tag = Some("NIP / NIM");
            } else if opts.guard_academic_data && has_grade_ctx && pats.grade_value_ctx.is_match(t) {
                matched_tag = Some("NILAI / IPK");
            } else if pats.credit_card.is_match(t) && luhn_valid(t) {
                matched_tag = Some("KARTU KREDIT");
            } else if has_otp_ctx && pats.otp_digits.is_match(t) {
                matched_tag = Some("KODE OTP");
            } else if has_bank_ctx && pats.iban_or_acct_ctx.is_match(t) {
                matched_tag = Some("REKENING");
            } else if line_lower.contains("ip") && pats.ipv4_private_or_public.is_match(t) {
                matched_tag = Some("IP ADDRESS");
            }

            if let Some(tag) = matched_tag {
                let x = (word.x - 8).max(0);
                let y = (word.y - 5).max(0);
                let w = (word.w + 16).min(screen_w - x);
                let h = (word.h + 10).min(screen_h - y);
                if w > 4 && h > 4 {
                    results.push(SensitiveMatch { x, y, w, h, tag });
                }
            }

            // Detect inline key=value secrets
            if t.contains('=') {
                let parts: Vec<&str> = t.splitn(2, '=').collect();
                if parts.len() == 2 && !parts[1].trim().is_empty() {
                    let k = parts[0].to_lowercase();
                    if k.contains("pass")
                        || k.contains("secret")
                        || k.contains("token")
                        || k.contains("key")
                        || k.contains("pwd")
                        || k.contains("auth")
                    {
                        let x = (word.x - 6).max(0);
                        let y = (word.y - 4).max(0);
                        let w = (word.w + 12).min(screen_w - x);
                        let h = (word.h + 8).min(screen_h - y);
                        results.push(SensitiveMatch {
                            x,
                            y,
                            w,
                            h,
                            tag: "KREDENSIAL",
                        });
                    }
                }
            }

            if label_trigger_idx.is_none() {
                if pats.sensitive_label.is_match(t) {
                    label_trigger_idx = Some(idx);
                    label_trigger_tag = if has_bank_ctx { "REKENING" } else { "KREDENSIAL" };
                } else if opts.guard_personal_address && pats.personal_info_label.is_match(t) {
                    label_trigger_idx = Some(idx);
                    label_trigger_tag = "DATA PRIBADI";
                } else if opts.guard_academic_data && pats.academic_id_label.is_match(t) {
                    label_trigger_idx = Some(idx);
                    label_trigger_tag = "DATA AKADEMIK";
                }
            }
        }

        // 2. Context-aware value masking after label ("Alamat: Jl. Telekomunikasi...", "TTL: Bandung, 12 Mei...", "NIP: 26000043")
        if let Some(lidx) = label_trigger_idx {
            if lidx + 1 < line.words.len() {
                let value_words = &line.words[lidx + 1..];
                let (x, y, w, h) = union_boxes(value_words, 8, 5);
                if w > 8 && h > 6 {
                    results.push(SensitiveMatch {
                        x,
                        y,
                        w: w.min(screen_w - x),
                        h: h.min(screen_h - y),
                        tag: label_trigger_tag,
                    });
                }
            }
        } else if has_secret_ctx {
            if pats
                .credit_card
                .find(&line.text)
                .map(|m| luhn_valid(m.as_str()))
                .unwrap_or(false)
            {
                let (x, y, w, h) = union_boxes(&line.words, 8, 5);
                results.push(SensitiveMatch {
                    x,
                    y,
                    w: w.min(screen_w - x),
                    h: h.min(screen_h - y),
                    tag: "KARTU KREDIT",
                });
            }
        }

        // 2b. Line-level email catch
        if pats.email.is_match(&line.text) || pats.email_fuzzy_domain.is_match(&line.text) {
            let email_words: Vec<OcrWordBox> = line
                .words
                .iter()
                .filter(|w| {
                    let wl = w.text.to_lowercase();
                    wl.contains('@')
                        || wl.contains("gmail")
                        || wl.contains("yahoo")
                        || wl.contains("outlook")
                        || wl.contains("hotmail")
                        || wl.contains("icloud")
                        || wl.contains("telkomuniversity")
                        || wl.contains(".com")
                        || wl.contains(".ac.id")
                        || wl.contains(".co.id")
                })
                .cloned()
                .collect();
            if !email_words.is_empty() {
                let (x, y, w, h) = union_boxes(&email_words, 8, 5);
                results.push(SensitiveMatch {
                    x,
                    y,
                    w: w.min(screen_w - x),
                    h: h.min(screen_h - y),
                    tag: "EMAIL",
                });
            }
        }

        // 2c. Financial amounts when enabled
        if opts.guard_financial_amounts
            && has_finance_ctx
            && pats.currency_amount.is_match(&line.text)
        {
            let amt_words: Vec<OcrWordBox> = line
                .words
                .iter()
                .filter(|w| {
                    let wl = w.text.to_lowercase();
                    wl.contains("rp")
                        || wl.contains("idr")
                        || wl.contains('$')
                        || w.text.chars().any(|c| c.is_ascii_digit())
                })
                .cloned()
                .collect();
            if !amt_words.is_empty() {
                let (x, y, w, h) = union_boxes(&amt_words, 8, 5);
                results.push(SensitiveMatch {
                    x,
                    y,
                    w: w.min(screen_w - x),
                    h: h.min(screen_h - y),
                    tag: "NOMINAL",
                });
            }
        }

        // 3. Multi-word Indonesian phone numbers
        if opts.guard_personal_address && pats.phone_id.is_match(&line.text) {
            let digit_words: Vec<OcrWordBox> = line
                .words
                .iter()
                .filter(|w| w.text.chars().any(|c| c.is_ascii_digit()))
                .cloned()
                .collect();
            if !digit_words.is_empty() {
                let (x, y, w, h) = union_boxes(&digit_words, 8, 5);
                results.push(SensitiveMatch {
                    x,
                    y,
                    w: w.min(screen_w - x),
                    h: h.min(screen_h - y),
                    tag: "NO. TELEPON",
                });
            }
        }
    }

    merge_overlapping(results)
}

fn merge_overlapping(boxes: Vec<SensitiveMatch>) -> Vec<SensitiveMatch> {
    let mut merged: Vec<SensitiveMatch> = Vec::new();
    for b in boxes {
        let mut combined = false;
        for m in &mut merged {
            let x1 = m.x.max(b.x);
            let y1 = m.y.max(b.y);
            let x2 = (m.x + m.w).min(b.x + b.w);
            let y2 = (m.y + m.h).min(b.y + b.h);
            let overlap = x2 >= x1 - 4 && y2 >= y1 - 2;
            if overlap && (m.y - b.y).abs() < 16 {
                let nx = m.x.min(b.x);
                let ny = m.y.min(b.y);
                let nr = (m.x + m.w).max(b.x + b.w);
                let nb = (m.y + m.h).max(b.y + b.h);
                m.x = nx;
                m.y = ny;
                m.w = nr - nx;
                m.h = nb - ny;
                combined = true;
                break;
            }
        }
        if !combined {
            merged.push(b);
        }
    }
    merged
}
