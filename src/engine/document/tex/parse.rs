//! Reading LaTeX math into the math tree. The parser knows the commands
//! the house style writes and the common ones beside them; a command it
//! does not know becomes an error node, set in place and reported, so one
//! unknown command never loses the rest of an equation.

use crate::document::math::symbols::{Alphabet, Class, class_of, is_bold, styled};
use crate::document::math::tree::{Node, StyleChoice, TableKind};
use crate::document::tex::commands::{accent, command_symbol, operator_name};

/// A token of TeX.
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Command(String),
    Character(char),
    Open,
    Close,
    Superscript,
    Subscript,
    Ampersand,
    RowBreak,
    Prime,
    /// The braced argument of a text command, as written, spaces kept.
    Text(String),
}

/// Commands whose argument is text, where spaces count.
const TEXT_COMMANDS: [&str; 7] = [
    "text",
    "textrm",
    "textup",
    "mbox",
    "textnormal",
    "textit",
    "textbf",
];

fn tokenize(tex: &str) -> Vec<Token> {
    let characters: Vec<char> = tex.chars().collect();
    let mut tokens = Vec::new();
    let mut position = 0;

    while position < characters.len() {
        let character = characters[position];
        position += 1;
        match character {
            '\\' => {
                let start = position;
                while position < characters.len() && characters[position].is_ascii_alphabetic() {
                    position += 1;
                }
                if position == start && position < characters.len() {
                    position += 1;
                }
                let name: String = characters[start..position].iter().collect();
                // A command made of letters swallows the spaces after it.
                if name.chars().all(|letter| letter.is_ascii_alphabetic()) {
                    while position < characters.len() && characters[position].is_whitespace() {
                        position += 1;
                    }
                }
                let is_text = TEXT_COMMANDS.contains(&name.as_str());
                tokens.push(if name == "\\" {
                    Token::RowBreak
                } else {
                    Token::Command(name)
                });
                if is_text && characters.get(position) == Some(&'{') {
                    let (text, end) = braced_text(&characters, position);
                    tokens.push(Token::Text(text));
                    position = end;
                }
            }
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '^' => tokens.push(Token::Superscript),
            '_' => tokens.push(Token::Subscript),
            '&' => tokens.push(Token::Ampersand),
            '\'' => tokens.push(Token::Prime),
            '~' => tokens.push(Token::Command(" ".to_owned())),
            '%' => {
                while position < characters.len() && characters[position] != '\n' {
                    position += 1;
                }
            }
            _ if character.is_whitespace() => {}
            _ => tokens.push(Token::Character(character)),
        }
    }

    tokens
}

/// The text inside the braces opening at `open`, as written, and the
/// position after the closing brace. Braces nest; an escaped brace is text.
fn braced_text(characters: &[char], open: usize) -> (String, usize) {
    let mut text = String::new();
    let mut depth = 0;
    let mut position = open;
    while position < characters.len() {
        let character = characters[position];
        position += 1;
        match character {
            '\\' if matches!(characters.get(position), Some('{' | '}')) => {
                text.push(character);
                text.push(characters[position]);
                position += 1;
            }
            '{' => {
                depth += 1;
                if depth > 1 {
                    text.push(character);
                }
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                text.push(character);
            }
            _ => text.push(character),
        }
    }

    (text, position)
}

/// Reads TeX math into its nodes.
#[must_use]
pub fn parse(tex: &str) -> Vec<Node> {
    let mut parser = Parser {
        tokens: tokenize(tex),
        position: 0,
        alphabet: Alphabet::Default,
    };

    parser.list(&[])
}

/// Where a list stops: a closing brace, a cell or row end, `\right`, `\middle`, `\end`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Close,
    Cell,
    Right,
    End,
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
    alphabet: Alphabet,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.position)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;

        token
    }

    fn stops(&self, stops: &[Stop]) -> bool {
        match self.peek() {
            None => true,
            Some(Token::Close) => stops.contains(&Stop::Close),
            Some(Token::Ampersand | Token::RowBreak) => stops.contains(&Stop::Cell),
            Some(Token::Command(name)) if name == "right" || name == "middle" => {
                stops.contains(&Stop::Right)
            }
            Some(Token::Command(name)) if name == "end" => stops.contains(&Stop::End),
            _ => false,
        }
    }

    /// Nodes up to one of `stops`, which is left unread.
    fn list(&mut self, stops: &[Stop]) -> Vec<Node> {
        let mut nodes = Vec::new();

        while !self.stops(stops) {
            match self.peek() {
                Some(Token::Superscript | Token::Subscript | Token::Prime) => {
                    let base = nodes.pop().unwrap_or(Node::Group(Vec::new()));
                    nodes.push(self.scripts(base));
                }
                Some(Token::Close | Token::Ampersand | Token::RowBreak) => {
                    // A stray closing brace or cell break outside a table is skipped.
                    self.position += 1;
                }
                _ => {
                    if let Some(node) = self.atom() {
                        let is_limits = matches!(self.peek(), Some(Token::Command(name)) if name == "limits" || name == "nolimits");
                        if is_limits {
                            let limits = matches!(self.next(), Some(Token::Command(name)) if name == "limits");
                            nodes.push(Node::Scripts {
                                base: Box::new(node),
                                sub: None,
                                sup: None,
                                primes: 0,
                                limits: Some(limits),
                            });
                        } else {
                            nodes.push(node);
                        }
                    }
                }
            }
        }

        nodes
    }

    fn scripts(&mut self, base: Node) -> Node {
        let (base, mut sub, mut sup, mut primes, limits) = match base {
            Node::Scripts {
                base,
                sub,
                sup,
                primes,
                limits,
            } => (base, sub, sup, primes, limits),
            other => (Box::new(other), None, None, 0, None),
        };

        loop {
            match self.peek() {
                Some(Token::Prime) if sup.is_none() => {
                    self.position += 1;
                    primes += 1;
                }
                Some(Token::Superscript) if sup.is_none() => {
                    self.position += 1;
                    sup = Some(Box::new(self.argument()));
                }
                Some(Token::Subscript) if sub.is_none() => {
                    self.position += 1;
                    sub = Some(Box::new(self.argument()));
                }
                _ => break,
            }
        }

        Node::Scripts {
            base,
            sub,
            sup,
            primes,
            limits,
        }
    }

    /// One argument: a braced group or a single token.
    fn argument(&mut self) -> Node {
        let node = if self.peek() == Some(&Token::Open) {
            self.position += 1;
            let nodes = self.list(&[Stop::Close]);
            self.position += 1;
            Node::Group(nodes)
        } else {
            self.atom().unwrap_or(Node::Group(Vec::new()))
        };

        node
    }

    /// An argument in another alphabet.
    fn argument_in(&mut self, alphabet: Alphabet) -> Node {
        let outer = std::mem::replace(&mut self.alphabet, alphabet);
        let node = self.argument();
        self.alphabet = outer;

        node
    }

    /// The raw text of a braced argument, as `\text` and `\begin` take.
    fn raw_argument(&mut self) -> String {
        let mut text = String::new();
        if let Some(Token::Text(written)) = self.peek() {
            text.clone_from(written);
            self.position += 1;
        } else if self.peek() == Some(&Token::Open) {
            self.position += 1;
            let mut depth = 1;
            while let Some(token) = self.next() {
                match token {
                    Token::Open => {
                        depth += 1;
                        text.push('{');
                    }
                    Token::Close => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        text.push('}');
                    }
                    Token::Character(character) => text.push(character),
                    Token::Command(name) if name == " " => text.push(' '),
                    Token::Command(name) => {
                        text.push('\\');
                        text.push_str(&name);
                    }
                    Token::Superscript => text.push('^'),
                    Token::Subscript => text.push('_'),
                    Token::Ampersand => text.push('&'),
                    Token::Prime => text.push('\''),
                    Token::RowBreak => text.push_str("\\\\"),
                    Token::Text(written) => text.push_str(&written),
                }
            }
        }

        text
    }

    /// An optional `[…]` argument, raw.
    fn optional_argument(&mut self) -> Option<String> {
        let found = if self.peek() == Some(&Token::Character('[')) {
            self.position += 1;
            let mut text = String::new();
            while let Some(token) = self.next() {
                match token {
                    Token::Character(']') => break,
                    Token::Character(character) => text.push(character),
                    _ => {}
                }
            }
            Some(text)
        } else {
            None
        };

        found
    }

    /// A symbol as its alphabet shows it: heavier when a bold alphabet
    /// has no bold form for it. `\boldsymbol` makes every symbol bold, and
    /// `\mathbf` only the ordinary ones, so its operators and punctuation
    /// stay as TeX's `\mathbf` leaves them.
    fn symbol(&self, character: char, shown: char, class: Class) -> Node {
        let is_heavy = is_bold(self.alphabet)
            && shown == character
            && !character.is_whitespace()
            && (self.alphabet == Alphabet::BoldSymbol || class == Class::Ordinary);

        if is_heavy {
            Node::Heavy(shown, class)
        } else {
            Node::Atom(shown, class)
        }
    }

    fn atom(&mut self) -> Option<Node> {
        let node = match self.next()? {
            Token::Character(character) => {
                // TeX sets a hyphen as a minus sign and an asterisk centered.
                let character = match character {
                    '-' => '−',
                    '*' => '∗',
                    other => other,
                };
                let shown = styled(character, self.alphabet);
                if self.alphabet == Alphabet::RoundHand && shown != character {
                    Node::RoundHand(shown)
                } else {
                    self.symbol(character, shown, class_of(character))
                }
            }
            Token::Open => {
                let nodes = self.list(&[Stop::Close]);
                self.position += 1;
                Node::Group(nodes)
            }
            Token::Command(name) => self.command(&name),
            // Text with no command before it is set as text.
            Token::Text(text) => Node::Text(text),
            Token::Close
            | Token::Superscript
            | Token::Subscript
            | Token::Ampersand
            | Token::RowBreak
            | Token::Prime => Node::Group(Vec::new()),
        };

        Some(node)
    }

    /// A delimiter after `\left`, `\right`, `\big`: a character or a command; `.` is none.
    fn delimiter(&mut self) -> Option<char> {
        let delimiter = match self.next() {
            Some(Token::Character('.')) | None => None,
            Some(Token::Character(character)) => Some(character),
            Some(Token::Command(name)) => command_symbol(&name).map(|(character, _)| character),
            Some(_) => None,
        };

        delimiter
    }

    fn command(&mut self, name: &str) -> Node {
        let alphabet = match name {
            "mathbf" | "bf" => Some(Alphabet::Bold),
            "boldsymbol" | "bm" => Some(Alphabet::BoldSymbol),
            "mathrm" | "rm" | "mathup" => Some(Alphabet::Roman),
            "mathit" | "it" => Some(Alphabet::Italic),
            "mathcal" | "cal" => Some(Alphabet::Script),
            "mathscr" => Some(Alphabet::RoundHand),
            "mathbb" => Some(Alphabet::DoubleStruck),
            "mathfrak" => Some(Alphabet::Fraktur),
            "mathsf" => Some(Alphabet::Sans),
            "mathtt" => Some(Alphabet::Monospace),
            _ => None,
        };
        match alphabet {
            Some(alphabet) => self.argument_in(alphabet),
            None => self.named(name),
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "one arm per command family reads as the table it is"
    )]
    fn named(&mut self, name: &str) -> Node {
        match name {
            "frac" | "tfrac" | "dfrac" | "cfrac" | "binom" | "tbinom" | "dbinom" => {
                let numerator = Box::new(self.argument());
                let denominator = Box::new(self.argument());
                let style = match name {
                    "tfrac" | "tbinom" => Some(StyleChoice::Text),
                    "dfrac" | "dbinom" | "cfrac" => Some(StyleChoice::Display),
                    _ => None,
                };
                let is_binomial = name.ends_with("binom");
                Node::Fraction {
                    numerator,
                    denominator,
                    style,
                    has_rule: !is_binomial,
                    delimiters: is_binomial.then_some(('(', ')')),
                }
            }
            "sqrt" => {
                let index = self
                    .optional_argument()
                    .map(|index| Box::new(Node::Group(parse(&index))));
                Node::Radical {
                    index,
                    radicand: Box::new(self.argument()),
                }
            }
            "left" => self.delimited(),
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "Bigl" | "biggl" | "Biggl" | "bigr"
            | "Bigr" | "biggr" | "Biggr" | "bigm" | "Bigm" => {
                let size = match name.trim_end_matches(['l', 'r', 'm']) {
                    "big" => 1,
                    "Big" => 2,
                    "bigg" => 3,
                    _ => 4,
                };
                let class = match name.chars().last() {
                    Some('l') => Class::Open,
                    Some('r') => Class::Close,
                    Some('m') => Class::Relation,
                    _ => Class::Ordinary,
                };
                match self.delimiter() {
                    Some(delimiter) => Node::Sized(delimiter, size, class),
                    None => Node::Space(0.0),
                }
            }
            "text" | "textrm" | "textup" | "mbox" | "textnormal" | "textit" | "textbf" => {
                Node::Text(self.raw_argument())
            }
            // A congruence's modulus, `a \equiv b \pmod{n}`, set apart from
            // what it qualifies, as amsmath sets it.
            "pmod" => {
                let modulus = self.argument();
                Node::Group(vec![
                    Node::Space(1.0),
                    Node::Atom('(', Class::Open),
                    Node::Operator("mod".to_owned(), false),
                    Node::Space(6.0 / 18.0),
                    modulus,
                    Node::Atom(')', Class::Close),
                ])
            }
            "bmod" => Node::Group(vec![
                Node::Space(4.0 / 18.0),
                Node::Operator("mod".to_owned(), false),
                Node::Space(4.0 / 18.0),
            ]),
            "operatorname" | "operatorname*" => {
                let text = self.raw_argument();
                Node::Operator(text, name.ends_with('*'))
            }
            "," | "thinspace" => Node::Space(3.0 / 18.0),
            ":" | ">" | "medspace" => Node::Space(4.0 / 18.0),
            ";" | "thickspace" => Node::Space(5.0 / 18.0),
            "!" | "negthinspace" => Node::Space(-3.0 / 18.0),
            " " => Node::Space(0.25),
            "enspace" => Node::Space(0.5),
            "quad" => Node::Space(1.0),
            "qquad" => Node::Space(2.0),
            "hspace" | "kern" | "mkern" | "hskip" => {
                let text = self.raw_argument();
                let ems =
                    crate::document::layout::units::Length::parse(&text).map_or(0.0, |length| {
                        match length {
                            crate::document::layout::units::Length::Points(points) => points / 10.0,
                            crate::document::layout::units::Length::Ems(ems) => ems,
                        }
                    });
                Node::Space(ems)
            }
            "displaystyle" => Node::Style(StyleChoice::Display),
            "textstyle" => Node::Style(StyleChoice::Text),
            "scriptstyle" | "scriptscriptstyle" => Node::Style(StyleChoice::Script),
            "phantom" => Node::Phantom(Box::new(self.argument())),
            "overset" | "stackrel" => {
                let over = self.argument();
                let base = self.argument();
                Node::Stack {
                    base: Box::new(base),
                    over: Some(Box::new(over)),
                    under: None,
                    brace: None,
                }
            }
            "underset" => {
                let under = self.argument();
                let base = self.argument();
                Node::Stack {
                    base: Box::new(base),
                    over: None,
                    under: Some(Box::new(under)),
                    brace: None,
                }
            }
            "overbrace" | "underbrace" => {
                let base = self.argument();
                let is_over = name == "overbrace";
                Node::Stack {
                    base: Box::new(base),
                    over: None,
                    under: None,
                    brace: Some(if is_over { '⏞' } else { '⏟' }),
                }
            }
            "underline" => {
                let base = self.argument();
                Node::Accent {
                    accent: '\u{332}',
                    is_wide: true,
                    base: Box::new(base),
                }
            }
            "not" => {
                let negated = self.atom();
                match negated {
                    Some(Node::Atom('=', class)) => Node::Atom('≠', class),
                    Some(Node::Atom('∈', class)) => Node::Atom('∉', class),
                    Some(Node::Atom(character, class)) => Node::Group(vec![
                        Node::Atom(character, class),
                        Node::Space(-0.5),
                        Node::Atom('/', Class::Ordinary),
                    ]),
                    other => other.unwrap_or(Node::Group(Vec::new())),
                }
            }
            "braket" | "bra" | "ket" => {
                let inner = self.argument();
                let nodes = match inner {
                    Node::Group(nodes) => nodes,
                    other => vec![other],
                };
                braket(name, nodes)
            }
            "begin" => self.environment(),
            "boxed" | "color" | "textcolor" | "mathstrut" | "tag" | "label" | "nonumber"
            | "notag" => {
                // Arguments these take carry nothing the page shows.
                if matches!(name, "color" | "tag" | "label") {
                    self.raw_argument();
                }
                if name == "textcolor" {
                    self.raw_argument();
                }
                if matches!(name, "boxed" | "textcolor") {
                    self.argument()
                } else {
                    Node::Group(Vec::new())
                }
            }
            "limits" | "nolimits" | "displaylimits" => Node::Group(Vec::new()),
            _ => {
                if let Some((accent, is_wide)) = accent(name) {
                    Node::Accent {
                        accent,
                        is_wide,
                        base: Box::new(self.argument()),
                    }
                } else if let Some((shown, limits)) = operator_name(name) {
                    Node::Operator(shown.to_owned(), limits)
                } else if let Some((character, class)) = command_symbol(name) {
                    self.symbol(character, styled(character, self.alphabet), class)
                } else {
                    Node::Error(format!("\\{name}"))
                }
            }
        }
    }

    /// `\left` has been read: the delimiter, the parts, and `\right`'s delimiter.
    fn delimited(&mut self) -> Node {
        let left = self.delimiter();
        let mut parts = vec![self.list(&[Stop::Right, Stop::End])];
        let mut middles = Vec::new();

        while matches!(self.peek(), Some(Token::Command(name)) if name == "middle") {
            self.position += 1;
            middles.push(self.delimiter().unwrap_or('|'));
            parts.push(self.list(&[Stop::Right, Stop::End]));
        }
        let right = if matches!(self.peek(), Some(Token::Command(name)) if name == "right") {
            self.position += 1;
            self.delimiter()
        } else {
            None
        };

        Node::Delimited {
            left,
            parts,
            middles,
            right,
        }
    }

    /// `\begin` has been read: the environment to its `\end`.
    fn environment(&mut self) -> Node {
        let name = self.raw_argument();
        let base = name.trim_end_matches('*');
        if base == "alignat" || base == "array" {
            self.raw_argument();
        }
        let (kind, delimiters) = match base {
            "aligned" | "align" | "alignat" | "alignedat" | "split" | "flalign" | "eqnarray" => {
                (TableKind::Aligned, (None, None))
            }
            "gathered" | "gather" | "equation" | "multline" => (TableKind::Gathered, (None, None)),
            "cases" => (TableKind::Cases, (Some('{'), None)),
            "rcases" => (TableKind::Cases, (None, Some('}'))),
            "pmatrix" => (TableKind::Matrix, (Some('('), Some(')'))),
            "bmatrix" => (TableKind::Matrix, (Some('['), Some(']'))),
            "Bmatrix" => (TableKind::Matrix, (Some('{'), Some('}'))),
            "vmatrix" => (TableKind::Matrix, (Some('|'), Some('|'))),
            "Vmatrix" => (TableKind::Matrix, (Some('‖'), Some('‖'))),
            _ => (TableKind::Matrix, (None, None)),
        };
        let mut rows = Vec::new();
        let mut gaps = Vec::new();
        let mut row = Vec::new();

        loop {
            row.push(self.list(&[Stop::Cell, Stop::End]));
            match self.next() {
                Some(Token::Ampersand) => {}
                Some(Token::RowBreak) => {
                    let gap = self
                        .optional_argument()
                        .and_then(|gap| crate::document::layout::units::Length::parse(&gap));
                    rows.push(std::mem::take(&mut row));
                    gaps.push(gap);
                }
                Some(Token::Command(end)) if end == "end" => {
                    self.raw_argument();
                    break;
                }
                _ => break,
            }
        }
        // A last row left empty by a trailing break is no row.
        let is_empty_row = row.len() == 1 && row[0].is_empty();
        if !is_empty_row || rows.is_empty() {
            rows.push(row);
            gaps.push(None);
        }

        Node::Table {
            kind,
            rows,
            gaps,
            delimiters,
        }
    }
}

/// `\braket{a | b}` as angle brackets grown to their contents, the bars in
/// it grown with them; `\bra` and `\ket` have one bracket and one bar.
fn braket(name: &str, nodes: Vec<Node>) -> Node {
    let mut parts = vec![Vec::new()];
    let mut middles = Vec::new();

    for node in nodes {
        if matches!(node, Node::Atom('|', _)) && name == "braket" {
            middles.push('|');
            parts.push(Vec::new());
        } else if let Some(part) = parts.last_mut() {
            part.push(node);
        }
    }
    let (left, right) = match name {
        "bra" => (Some('⟨'), Some('|')),
        "ket" => (Some('|'), Some('⟩')),
        _ => (Some('⟨'), Some('⟩')),
    };

    Node::Delimited {
        left,
        parts,
        middles,
        right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_attach_to_their_base() {
        let nodes = parse("A_m^{2}");
        assert!(matches!(
            &nodes[..],
            [Node::Scripts {
                sub: Some(_),
                sup: Some(_),
                ..
            }]
        ));
    }

    #[test]
    fn a_modulus_is_set_apart_in_parentheses() {
        let nodes = parse("a \\pmod{2π}");
        let Node::Group(parts) = &nodes[1] else {
            panic!("expected the modulus as a group, not {:?}", nodes[1]);
        };
        assert_eq!(parts[1], Node::Atom('(', Class::Open));
        assert_eq!(parts[2], Node::Operator("mod".to_owned(), false));
        assert_eq!(parts[5], Node::Atom(')', Class::Close));
        assert!(matches!(
            &parse("a \\bmod b")[1],
            Node::Group(parts) if parts[1] == Node::Operator("mod".to_owned(), false)
        ));
    }

    #[test]
    fn text_keeps_its_spaces() {
        assert_eq!(
            parse("x \\quad \\text{in } \\mathbf{f}")[2],
            Node::Text("in ".to_owned())
        );
        assert_eq!(
            parse("\\text{ for {all} \\{x\\}}"),
            vec![Node::Text(" for {all} \\{x\\}".to_owned())]
        );
    }

    #[test]
    fn alphabets_style_their_letters() {
        assert_eq!(
            parse("\\mathbf{v}"),
            vec![Node::Group(vec![Node::Atom('𝐯', Class::Ordinary)])]
        );
        assert_eq!(parse("x"), vec![Node::Atom('𝑥', Class::Ordinary)]);
    }

    #[test]
    fn delimiters_grow_around_their_parts() {
        let nodes = parse("\\left. \\frac{a}{b} \\right|_{s = 0}");
        let Node::Scripts { base, .. } = &nodes[0] else {
            panic!("expected scripts on the delimited group");
        };
        assert!(matches!(
            **base,
            Node::Delimited {
                left: None,
                right: Some('|'),
                ..
            }
        ));
    }

    #[test]
    fn aligned_rows_and_empty_rows() {
        let nodes = parse("\\begin{aligned} a &= b \\\\ \\\\ c &= d \\end{aligned}");
        let Node::Table { rows, kind, .. } = &nodes[0] else {
            panic!("expected a table");
        };
        assert_eq!(*kind, TableKind::Aligned);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].len(), 2);
    }

    #[test]
    fn unknown_commands_are_kept_as_errors() {
        assert_eq!(
            parse("\\frobnicate"),
            vec![Node::Error("\\frobnicate".to_owned())]
        );
    }

    #[test]
    fn mathcal_is_chancery_and_mathscr_is_round_hand() {
        assert_eq!(
            parse("\\mathcal{C}"),
            vec![Node::Group(vec![Node::Atom('𝒞', Class::Ordinary)])]
        );
        assert_eq!(
            parse("\\mathscr{C}"),
            vec![Node::Group(vec![Node::RoundHand('𝒞')])]
        );
    }

    #[test]
    fn a_bold_alphabet_sets_heavier_what_it_has_no_bold_form_for() {
        assert_eq!(
            parse("\\boldsymbol{\\nabla}"),
            vec![Node::Group(vec![Node::Atom('𝛁', Class::Ordinary)])]
        );
        assert_eq!(
            parse("\\boldsymbol{\\times}"),
            vec![Node::Group(vec![Node::Heavy('×', Class::Binary)])]
        );
        assert_eq!(
            parse("\\mathbf{x + ℏ}"),
            vec![Node::Group(vec![
                Node::Atom('𝐱', Class::Ordinary),
                Node::Atom('+', Class::Binary),
                Node::Heavy('ℏ', Class::Ordinary),
            ])],
            "\\mathbf leaves its operators alone"
        );
    }

    #[test]
    fn a_hyphen_is_a_minus_sign() {
        assert_eq!(parse("-"), vec![Node::Atom('−', Class::Binary)]);
    }

    #[test]
    fn primes_are_counted_apart_from_the_superscript() {
        let nodes = parse("f''^2_k");
        assert!(matches!(
            &nodes[..],
            [Node::Scripts {
                sub: Some(_),
                sup: Some(_),
                primes: 2,
                ..
            }]
        ));
    }
}
