//! 引文与参考文献解析使用的全部正则，统一用 `OnceLock` 惰性编译。
//!
//! 每个正则都注明用途与已知的语言/格式陷阱，改动时必须回归对应夹具。

use regex::Regex;
use std::sync::OnceLock;

// 直接匹配原文字节范围，只在生成匹配键时转换全角数字和字母。
pub(super) const YEAR_DIGITS: &str = r"(?:[1１][89８９]|[2２][0０])[0-9０-９]{2}";
pub(super) const YEAR_SUFFIX: &str = r"[a-zａ-ｚ]?";
pub(super) const PAGE_PREFIX: &str = r"[pｐ]{1,2}";

/// 年份：18xx/19xx/20xx 四位数字，可带字母后缀（如 2024a）。
///
/// 陷阱：不能使用 Unicode 的 `\b`——中文“2024年第 3 期”中，年份两侧的
/// 汉字也属于 word character，会使词边界失效；边界检查见 `year_matches`。
pub(crate) fn year_re() -> &'static Regex {
    static YEAR: OnceLock<Regex> = OnceLock::new();
    YEAR.get_or_init(|| {
        Regex::new(&format!("(?i){YEAR_DIGITS}{YEAR_SUFFIX}")).expect("年份正则表达式有效")
    })
}

pub(super) fn paired(open: char, close: char) -> bool {
    matches!(
        (open, close),
        ('(' | '（', ')' | '）') | ('[' | '［', ']' | '］') | ('【', '】') | ('〔', '〕')
    )
}

pub(super) struct PageSuffix {
    pub len: usize,
    pub bare: bool,
}

/// 解析和查漏共用原文页码范围。只有逗号加数字时还需要额外证据。
pub(super) fn page_suffix(text: &str) -> Option<PageSuffix> {
    static PAGES: OnceLock<Regex> = OnceLock::new();
    let re = PAGES.get_or_init(|| {
        let range = r"[0-9０-９]+(?:\s*[-–—－~～]\s*[0-9０-９]+)?";
        Regex::new(&format!(
            r"(?i)^\s*(?P<separator>[,，:：])\s*(?P<mark>{PAGE_PREFIX}[.．]?|第)?\s*(?:{range}(?:\s*[,，、]\s*{range})*)(?P<unit>\s*页)?"
        )).unwrap()
    });
    let pages = re.captures(text)?;
    Some(PageSuffix {
        len: pages.get(0).unwrap().end(),
        bare: matches!(&pages["separator"], "," | "，")
            && pages.name("mark").is_none()
            && pages.name("unit").is_none(),
    })
}

/// 明确的英文报告题名。题名中的 and、撇号和尾部大写词都不能拆作作者。
pub(super) fn english_reports(text: &str) -> impl Iterator<Item = regex::Captures<'_>> {
    review_position_re()
        .captures_iter(text)
        .filter(|hit| hit.name("english").is_some())
}

/// 未被常规引文覆盖的年份位置。页码和报告标题提供额外线索。
pub(crate) fn review_position_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let title = concat!(
            r"(?P<report>《[^《》\n]{2,80}报告》|(?P<english>(?-i:(?-u:\b)Research\s+Report\s+on\s+",
            r"(?:(?:\p{Lu}[\p{Latin}’'\-]*|a|an|the|and|or|of|in|on|for|to|with|from)\s+)*",
            r"\p{Lu}[\p{Latin}’'\-]*)))"
        );
        Regex::new(&format!(r"(?ix)
            {title}\s*[(（]\s*(?P<report_year>{YEAR_DIGITS})\s*[)）]
            | [(（]\s*(?P<pages_year>{YEAR_DIGITS}{YEAR_SUFFIX}
                (?:\s*[,，、]\s*(?:{YEAR_DIGITS}{YEAR_SUFFIX}|[a-zａ-ｚ]))*)\s*[,，]\s*
              (?:{PAGE_PREFIX}[.．]\s*\d+(?:\s*[-–－]\s*\d+)?|第\s*\d+(?:\s*[-–－]\s*\d+)?\s*页)\s*[)）]
            | [\[［]\s*(?P<bracket_year>{YEAR_DIGITS}{YEAR_SUFFIX})\s*[\]］]"
        )).expect("复核位置正则有效")
    })
}

/// 方括号、圆括号、带空格的序号，以及汉字前紧排的「1.张三」。initial 保留首字。
pub(crate) fn explicit_number_re() -> &'static Regex {
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    NUMBER.get_or_init(|| {
        Regex::new(
            r"^\s*(?:\[(?P<bracket>\d+)\]\s*|\((?P<paren>[0-9]{1,3})\)\s*|(?P<period>\d+)[.)]\s+|(?P<compact>[0-9]{1,3})\.(?P<initial>\p{Han}))",
        )
        .expect("编号正则表达式有效")
    })
}

/// 正文与文末共用姓名中的分隔字符，避免把复姓的一半识别为另一位作者。
pub(crate) const NAME_DASHES: &[char] = &['-', '‐', '‑', '–', '—'];

pub(super) fn name_letters() -> String {
    let dashes: String = NAME_DASHES.iter().collect();
    format!(r"[\p{{L}}\p{{M}}'’{}]", regex::escape(&dashes))
}

/// 英文“姓, 首字母”写法：`Sun, P. and Cai, Y.`。
/// 姓氏字符类排除点号：`He Z., X. Lu` 中“He Z.”的姓是 `He`，若允许点号，
/// 会把 `He Z.` 整体吞入姓氏（归一化为 `hez`），导致作者键错误。
pub(crate) fn person_with_initials_re() -> &'static Regex {
    static AUTHORS: OnceLock<Regex> = OnceLock::new();
    AUTHORS.get_or_init(|| {
        Regex::new(r"(?P<surname>[^0-9,，;&()（）.]{1,80}?)\s*[,，]\s*(?:[A-Z][A-Za-z]?\.\s*)+")
            .expect("作者正则表达式有效")
    })
}

/// 英文“姓 首字母”写法：`Chang E. C., Luo Y., Ren J.`；末位作者可直接接年份。
pub(crate) fn initials_before_comma_re() -> &'static Regex {
    static AUTHORS: OnceLock<Regex> = OnceLock::new();
    AUTHORS.get_or_init(|| {
        Regex::new(&format!(
            r"(?P<surname>\p{{Lu}}{}*)\s+(?:[A-Z](?:\.)?\s*)+(?:[,，]|\(?\s*$)",
            name_letters()
        ))
        .expect("英文前置缩写作者正则表达式有效")
    })
}

/// 英文“首字母在姓前”写法：`I. Merriford, and W. Stone.`（条目末位作者常无逗号）。
/// 与 `person_with_initials_re`（姓, 首字母）互补，覆盖混合形式条目：
/// `Chen, Q., I. Merriford, and W. Stone. 2010`。
/// 姓氏要求至少两个字母，避免把“姓 首字母,”写法中的单独首字母（如 `E. C.` 的 `C`）误判为姓氏。
pub(crate) fn initials_before_surname_re() -> &'static Regex {
    static AUTHORS: OnceLock<Regex> = OnceLock::new();
    AUTHORS.get_or_init(|| {
        Regex::new(&format!(
            r"(?:\b[A-Z]\.\s*)+(?P<surname>\p{{Lu}}{}+)\b",
            name_letters()
        ))
        .expect("英文前置首字母作者正则表达式有效")
    })
}

/// 条目开头的连接词 `and` / `&`，在归一化作者时剥除。
pub(crate) fn leading_author_connector_re() -> &'static Regex {
    static CONNECTOR: OnceLock<Regex> = OnceLock::new();
    CONNECTOR
        .get_or_init(|| Regex::new(r"(?i)^\s*(?:and|&)\s+").expect("英文作者连接词正则表达式有效"))
}

pub(super) const DOTTED_INITIALS: &str = r"\p{Lu}\p{M}*[.．](?:[\s-]*\p{Lu}\p{M}*[.．])*";

// 正文和文末保留同一组姓氏前缀，避免把 van den Berg 指向同年的 Berg。
pub(super) const PARTICLES: &str = concat!(
    // da Costa de Silva 中间的实词也属于姓氏。
    r"(?:(?i:d[ae])\s+\p{Lu}\p{Latin}+\s+(?i:d[ae])\s+)?",
    r"(?:(?i:van|von|de(?:\s+l[oa]s)?|del|der|den|da|di|dos|das|della|dalla|du|la|le|el)\s+)*"
);

pub(super) fn surname() -> String {
    // 独立的 do 可能是助动词，只有明确的姓名结构才在这里接受。
    format!(r"(?:do\s+)?{PARTICLES}\p{{Lu}}{}+", name_letters())
}

/// 正文明确写出的名字缩写与姓。名单、叙述式、查漏和逐位提取共用。
pub(super) fn initialed_surname() -> String {
    format!(r"{DOTTED_INITIALS}\s*{}", surname())
}

// & 可以紧排。and 前保留分隔，避免拆开 Roland 这样的姓氏。
const JOIN: &str = r"(?:(?:[,，]\s*|\s+)(?i:and)\s+|[,，]?\s*(?:以及|[&＆和与及])\s*)";

// 只扩展机构署名，保留普通行文 “the work of Smith” 中的 Smith。
fn agency() -> String {
    let word = format!(r"\p{{Lu}}{}*", name_letters());
    let head = concat!(
        "Institute|Centre|Center|Council|Committee|Bureau|Bank|University|",
        "Department|Ministry|Office|Commission|Society|Division|Association|Academy|",
        "Organization|Organisation|Alliance|Foundation"
    );
    format!(
        r"(?:(?:(?i:the)\s+)?(?:[A-Z][a-zA-Z-]+\s+){{0,2}}(?:{head})\s+(?:of|for|on)\s+|(?i:the)\s+){word}(?:\s+{word}){{0,3}}"
    )
}

// 逗号分隔的英文姓氏至少需要末尾的并列词或省略标志，避免拆开“姓, 首字母”。
fn english_list_pattern() -> String {
    let surname = format!(r"(?:{DOTTED_INITIALS}\s*)?{}", surname());
    let last = format!(r"(?:{surname}|{}|\p{{Han}}{{2,4}})", agency());
    let et_al = r"(?i:et\s+al)\.?";
    // et al. 前省去末逗号时至少列出三人，排除“Moreover, Hayes et al.”。
    format!(
        r"{surname}(?:(?:\s*[,，、]\s*{surname})+(?:{JOIN}{last}(?:\s+{et_al})?|[,，]\s*(?:{surname}\s+)?{et_al})|[,，]\s*(?:(?i:and)\s+|(?:以及|[&＆和与及])\s*){surname}(?:\s+{et_al})?|(?:\s*、\s*{surname})+)"
    )
}

pub(super) fn english_list_re() -> &'static Regex {
    static LIST: OnceLock<Regex> = OnceLock::new();
    LIST.get_or_init(|| Regex::new(&format!("^{}$", english_list_pattern())).unwrap())
}

/// 叙述式和查漏对普通姓氏的大小写要求不同，缩写与并列名单共用规则。
pub(super) fn english_byline(plain: &str) -> String {
    let list = english_list_pattern();
    let named = initialed_surname();
    let inverted = format!(r"{}\s*[,，]\s*{DOTTED_INITIALS}", surname());
    // 倒置或纯逗号的缩写名单保留整段供人工核对，不能把末位单独算作独著。
    let uncertain = format!(r"{inverted}(?:\s*[,，]\s*{inverted})*|{named}(?:\s*[,，]\s*{named})+");
    let agency = agency();
    // 中英文名单可换用连接词，整组机构也可与个人并列。
    let person = format!(r"(?:{agency}|{named}|(?:do\s+)?{plain}|\p{{Han}}{{2,}}?)");
    let joined = format!(r"{person}(?:(?:{JOIN}|\s*、\s*){person})+");
    format!(
        r"(?:{list}|{joined}|{agency}|(?:{uncertain}|{named}|{plain})(?:{JOIN}(?:{named}|{inverted}|{plain}))?)"
    )
}

// 正文和查漏保留同一份中文名单，空格不能让末位作者单独匹配。
pub(super) const HAN_BYLINE: &str = r"\p{Han}{2,}?(?:\s*(?:以及|[、和与及])\s*\p{Han}{2,}?)*";

/// 叙述式引文的作者片段：英文（含 van/von 前缀、and/& 连接、et al.）或中文（和/与/、连接）。
pub(crate) fn narrative_author_re() -> &'static Regex {
    static NARRATIVE: OnceLock<Regex> = OnceLock::new();
    NARRATIVE.get_or_init(|| {
        let letters = name_letters();
        let word = format!(r"\p{{Lu}}{letters}*");
        let names = english_byline(&format!(r"{PARTICLES}{word}(?:\s+{word}){{0,3}}"));
        let latin = format!(r"{names}(?:(?:[,，]\s*|\s+)(?i:et\s+al)\.)?");
        Regex::new(&format!(r"(?P<authors>{latin}|{HAN_BYLINE}(?:\s*等)?)\s*$"))
            .expect("叙述式引文正则表达式有效")
    })
}

/// 标题前缀：`第X章` 或 `1. / 1)` 数字编号。
pub(crate) fn heading_prefix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:第[0-9一二三四五六七八九十]+章\s*|\d+(?:\.\d+)*[.)]?\s*)")
            .expect("标题正则表达式有效")
    })
}

pub(crate) fn english_et_al_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\bet\s+al\b").expect("英文作者省略标记正则表达式有效"))
}

/// 作者表达式前缀：see/also/cf./e.g./following/according to/as in/based on/例如/参见。
///
/// 英文前缀后跟空白（`see Smith`）或缩写后的逗号（`e.g., Lee`），避免误剥 `seeSmith`。
/// 中文前缀后允许零空白（`参见张三`），中文行文与作者之间本来就没有空格，
/// 原先的 `\s+` 使中文前缀永不生效。
pub(crate) fn author_prefix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^(?:(?:(?:cf|e\.g)\.|however|moreover|similarly|thus)[,，]\s*|(?:see(?:\s+also)?|cf\.?|e\.g\.?|following|according\s+to|as\s+in|based\s+on)\s+|例如|参见)",
        )
        .expect("作者前缀正则表达式有效")
    })
}

/// 中文行文引述词：而/但/然而/此外/同时/另外/其中/这/正如/有鉴于此/本文参考/我们参考，
/// 以及引用出处时最常见的 如/见/参见/根据/据/引自/援引/转引/另见/又见/详见/资料来源。
/// 叙述式与括号式引文（如 `本文参考李瑶和张远明（2019）`、`（如余青禾和罗南辰，2012）`）
/// 中引述词与中文作者无标点隔断，`narrative_author_re` 的中文分支会把整段连续汉字
/// 吞入作者表达式，必须剥离。匹配位置从 0 开始（`^`）：这些词只剥离作者表达式开头的
/// 引述词，不能出现在作者键中间（如 `王和李` 中的 `和`）。
///
/// 词表按“多字词在前”排列，供调用方按词长降序逐个尝试；单字引述词同时是罕见姓氏
/// （见/据），剥离守卫见 `citation::strip_chinese_connectors`。
pub(crate) fn multi_char_connector_words() -> &'static [&'static str] {
    &[
        "本研究采用了",
        "进一步参见",
        "本文采用了",
        "本研究参考",
        "本文借鉴",
        "本文采用",
        "本文参考",
        "我们参考",
        "资料来源",
        "有鉴于此",
        "这与",
        "这和",
        "根据",
        "依照",
        "参见",
        "参照",
        "引自",
        "援引",
        "转引",
        "另见",
        "又见",
        "详见",
        "正如",
        "然而",
        "此外",
        "同时",
        "另外",
        "其中",
    ]
}

/// 单字引述词，需配合“剥离后仍是作者材料”的守卫使用。
pub(crate) fn single_char_connector_words() -> &'static [&'static str] {
    &["而", "但", "这", "如", "见", "据"]
}

/// 英文冠词 the。
pub(crate) fn leading_the_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^the\s+").expect("冠词正则表达式有效"))
}

/// 署名末尾的省略标记，正文与文末姓名归一化共用。
pub(crate) fn trailing_et_al_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:\bet\s+al\.?|等人?)\s*$").expect("et al 正则表达式有效"))
}

/// 英文连接词 and（替换为分隔符）。
pub(crate) fn and_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s+and\s+").expect("and 正则表达式有效"))
}

/// 数字引文的方括号模式（含中文全角括号）。
pub(crate) fn bracket_pattern_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[\[［](?P<content>[^\[［\]］]+)[\]］]").expect("数字方括号正则表达式有效")
    })
}

/// 数字引文的圆括号模式（含中文全角括号）。
pub(crate) fn paren_pattern_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[\(（](?P<content>[^()（）]+)[\)）]").expect("数字圆括号正则表达式有效")
    })
}

/// GB/T 7714 文献类型标识：`[J]`、`[M]`、`[EB/OL]` 等（含全角方括号）。
///
/// 参考 TaShan-PaperChecker 的 `_DOC_TYPE_RE`。条目编号 `[1]` 也是方括号数字，
/// 由调用方（`reference_kind`）过滤纯数字内容。
pub(crate) fn doc_type_marker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"[\[［]\s*(?P<kind>[A-Za-z]+(?:/[A-Za-z]+)?)\s*[\]］]")
            .expect("文献类型标识正则表达式有效")
    })
}

/// 作者区末尾的编著者标识：`张三（编）`、`张三 主编`、`李四（译）`、`王五 校`。
///
/// GB/T 中文条目常见写法，剥除后才能得到干净的作者名。
pub(crate) fn editor_marker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:[（(]\s*(?:主?编|编著|译|校|点校)\s*[）)]|\s*(?:主编|编著|译|校|点校))\s*$")
            .expect("编著者标识正则表达式有效")
    })
}

/// 条目开头的单个小写缩写，用于核对署名顺序和未解析的候选。
pub(crate) fn lowercase_initial_first_author_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^(?P<name>(?P<family>[A-Z][A-Za-z'’\-]+)\s*[,，]\s*(?P<given>[a-z]\.))(?:\s|[,，]|$)",
        )
        .expect("小写首字母作者正则表达式有效")
    })
}
