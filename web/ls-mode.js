// CodeMirror 6 language support for the leadsheet (.ls) format:
// a StreamLanguage tokenizer plus the playground's highlight/theme styles.
// The tokenizer is presentation-only — leadsheet-wasm `check` is the
// authority on validity.

import {
  EditorView,
  StreamLanguage,
  syntaxHighlighting,
  HighlightStyle,
  tags as t,
} from "./vendor/codemirror.js";

// Lane lines are indented: `  K |x...|`.
const LANE_LINE = /^\s+(K2?|S2?|st|cp|hp|h|O|C2?|Cs|Cn|R2?|rb|T[1-6]|tm|cb|vs|B[12]|cg[123]|d\d{1,3})\s*\|/;
const EASE = /^(lin|hold|smooth|exp|bez)\b/;

const lsStream = {
  name: "leadsheet",

  startState() {
    // mode: what a pattern body holds ("mel" | "chord" | "drums")
    // line: what kind of line the cursor is on
    return { mode: "mel", line: null, inBody: false };
  },

  token(stream, state) {
    if (stream.sol()) {
      state.inBody = false;
      const text = stream.string;
      const trimmed = text.trimStart();
      if (trimmed.startsWith("//")) {
        stream.skipToEnd();
        return "comment";
      }
      if (trimmed.startsWith("@")) state.line = "auto";
      else if (/^(song:|instruments:|bind\s)/.test(trimmed)) state.line = "directive";
      else if (trimmed.startsWith("arrangement:")) state.line = "arrangement";
      else if (!text.includes("|") && text.includes("[")) state.line = "row";
      else if (LANE_LINE.test(text)) state.line = "lane";
      else if (/^\s*[A-Za-z][\w-]*\s+[A-Za-z]/.test(text) && !/^\s/.test(text)) state.line = "pattern";
      else state.line = "body";
      if (state.line === "lane") state.mode = "drums";
    }
    if (stream.eatSpace()) return null;

    if (state.line === "arrangement") {
      stream.skipToEnd();
      return "heading";
    }
    if (state.line === "directive") {
      if (stream.match(/^(song|instruments|tempo|meter|key|swing|grid):/)) return "keyword";
      if (stream.match(/^bind\b/)) return "keyword";
      if (stream.match(/^\d+([./]\d+)*%?/)) return "number";
      if (stream.match(/^(kit|cc\d+|bend|at|poly\d+|n?rpn\d+|prog)\b/)) return "number";
      if (stream.match(/^[A-Za-z][\w.-]*/)) return "variableName";
      stream.next();
      return null;
    }
    if (state.line === "auto") {
      if (stream.match(/^@[\w.-]+/)) return "modifier";
      if (stream.match(EASE)) return "keyword";
      if (stream.match(/^-?\d+([./]\d+)?/)) return "number";
      if (stream.match(/^[{}]/)) return "bracket";
      stream.next();
      return null;
    }
    if (state.line === "row") {
      if (stream.match(/^\/\/.*/)) return "comment";
      if (stream.match(/^[^[\]+:]+:(?=\s*\[)/)) return "heading";
      if (stream.match(/^:[ts]-?\d+/)) return "modifier";
      if (stream.match(/^x\d+\b/)) return "number";
      if (stream.match(/^z\b/)) return "null";
      if (stream.match(/^[[\]+]/)) return "bracket";
      if (stream.match(/^[A-Za-z][\w-]*/)) return "labelName";
      stream.next();
      return null;
    }

    if (state.line === "pattern" && !state.inBody) {
      if (stream.column() === 0 && stream.match(/^[A-Za-z][\w-]*/)) {
        state.mode = "mel";
        return "labelName";
      }
      if (stream.match(/^~[\w-]+/)) return "labelName";
      if (stream.match(/^@(ppp|pp|p|mp|mf|ff|f)\b/)) return "modifier";
      if (stream.match(/^\d+\/\d+/)) return "number";
      const instr = stream.match(/^[A-Za-z][\w-]*\*?/);
      if (instr) {
        if (instr[0] === "drums") state.mode = "drums";
        else if (instr[0].endsWith("*")) state.mode = "chord";
        return "variableName";
      }
    }
    if (state.line === "lane" && !state.inBody && stream.match(/^[A-Za-z]+\d*/)) return "keyword";

    if (stream.eat("|")) {
      state.inBody = true;
      return "bracket";
    }
    if (!state.inBody) {
      stream.next();
      return null;
    }

    // --- inside a pattern body ---
    if (state.mode === "drums") {
      if (stream.match(/^\(\d+:\d+/)) return "paren";
      if (stream.eat(")")) return "paren";
      if (stream.match(/^[xX]+/)) return "atom";
      if (stream.match(/^o+/)) return "meta";
      if (stream.match(/^[234]+/)) return "number";
      if (stream.match(/^\.+/)) return "punctuation";
      stream.next();
      return null;
    }

    if (state.mode === "chord") {
      if (stream.match(/^z/)) return "null";
      if (stream.match(/^\./)) return "punctuation";
      if (stream.match(/^[A-G][#b]?[\w#+]*(\([0-9]\))?(\/[A-G][#b]?)?/)) return "className";
      stream.next();
      return null;
    }

    // melodic
    if (stream.match(/^z(\d+(\/\d+)?|\/\d+)?/)) return "null";
    if (stream.match(/^[>~]/)) return "modifier";
    if (stream.match(/^[\^_=]{0,2}[A-Ga-g][,']*/)) return "atom";
    if (stream.match(/^\(\d+/)) return "paren";
    if (stream.match(/^(\d+(\/\d+)?|\/\d+)/)) return "number";
    if (stream.eat(")")) return "paren";
    if (stream.match(/^[[\]]/)) return "bracket";
    if (stream.eat("-")) return "modifier";
    if (stream.eat("&")) return "keyword";
    stream.next();
    return null;
  },
};

export const lsLanguage = StreamLanguage.define(lsStream);

export const lsHighlight = syntaxHighlighting(
  HighlightStyle.define([
    { tag: t.comment, color: "#7d8899", fontStyle: "italic" },
    { tag: t.labelName, color: "#d98e4a", fontWeight: "600" },
    { tag: t.variableName, color: "#6fa8dc" },
    { tag: t.className, color: "#d47fa6" },
    { tag: t.atom, color: "#e8e3da" },
    { tag: t.number, color: "#d99a6c" },
    { tag: t.keyword, color: "#7fc97f" },
    { tag: t.heading, color: "#e8e3da", fontWeight: "700" },
    { tag: t.modifier, color: "#e0b06c" },
    { tag: t.meta, color: "#9a86b8" },
    { tag: t.null, color: "#5d6b80" },
    { tag: t.punctuation, color: "#4a566a" },
    { tag: t.bracket, color: "#8b96a6" },
    { tag: t.paren, color: "#7fc97f" },
  ])
);

export const lsTheme = EditorView.theme(
  {
    ".cm-scroller": { overflow: "auto" },
    "&": {
      backgroundColor: "#0b1522",
      color: "#e8e3da",
      fontSize: "14px",
      height: "100%",
    },
    ".cm-content": {
      fontFamily: '"SF Mono", "Fira Code", Menlo, Consolas, monospace',
      caretColor: "#d99a6c",
      paddingBottom: "40vh",
    },
    ".cm-cursor": { borderLeftColor: "#d99a6c" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": {
      backgroundColor: "#2c3a5c88",
    },
    ".cm-activeLine": { backgroundColor: "#13223a80" },
    ".cm-gutters": {
      backgroundColor: "#0b1522",
      color: "#4a566a",
      border: "none",
      borderRight: "1px solid #1f2a44",
    },
    ".cm-activeLineGutter": { backgroundColor: "#13223a" },
    ".cm-lintRange-error": {
      backgroundImage: "none",
      textDecoration: "underline wavy #e06c6c",
      textUnderlineOffset: "3px",
    },
    ".cm-lintRange-warning": {
      backgroundImage: "none",
      textDecoration: "underline wavy #e0c36c",
      textUnderlineOffset: "3px",
    },
    ".cm-tooltip": {
      backgroundColor: "#1f2a44",
      color: "#e8e3da",
      border: "1px solid #2c3a5c",
      fontFamily: '"SF Mono", Menlo, monospace',
      fontSize: "12.5px",
    },
    ".cm-panels": { backgroundColor: "#13223a", color: "#e8e3da" },
  },
  { dark: true }
);
