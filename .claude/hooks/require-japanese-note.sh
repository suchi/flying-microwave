#!/bin/sh
# PreToolUse hook for every tool (registered in .claude/settings.json).
#
# Text that the agent writes before a tool call is shown to the maintainer.
# AGENTS.md (language rules, the principle) requires it to be in Japanese,
# but the Stop hook checks only the last reply of a turn, and English notes
# between tool calls kept coming back (docs/incidents/0005, 0015, 0018).
# The text was already shown; the hook can only make the agent rewrite it.
#
# What is checked: the transcript is written asynchronously and may not yet
# hold the message of this very call when the hook runs (Hooks reference,
# transcript_path). In a cloud session it was written about 0.5 seconds
# after the hook had read it, so looking only for this call's message let
# everything through (docs/incidents/0022). So the hook checks every
# assistant message with a tool call that is already in the recent part of
# the transcript. The text of a message makes the hook deny the call, once
# per message, when it has Latin letters but no Japanese characters, or
# when one of its sentences has four or more English words and no Japanese
# characters (docs/incidents/0052: an English sentence followed by Japanese
# passed). How sentences and words are found is written at the check below.
# The ids of the messages already reported are kept in a state file per
# session. A note written late is reported at the next call; one already
# written is reported at once. When the check changes, a session that goes
# on reports, once each, the messages of the last 200 lines that the old
# check let through. Replies without a tool call are left to the Stop hook.
#
# A note shown to the maintainer was once missing from the transcript, and
# only the thinking of the same message held it (docs/incidents/0037). So a
# message with a tool call, no text and English-only thinking is reported
# too, once, through additionalContext and without stopping the call:
# English thinking itself is allowed (AGENTS.md, language rules), so the
# thinking is checked only as a whole, not sentence by sentence.
#
# Subagent calls (agent_id set) pass: their messages are not in the main
# transcript, and the main agent's text must not stop them. Their reports
# are checked by the SubagentStop hook.
#
# State: the same directory as require-japanese-reply.sh, private to the
# user (checked; under /tmp it could be someone else's). Without a usable
# state file the hook cannot report a message only once, so it stops
# nothing.
#
# Requires jq (docs/development/onboarding.md, section 6.3). This is a
# language check, not a security guard, so without jq, a transcript, or a
# parsable payload the hook does not block anything.

input=$(cat)

# A syntax error in this file makes sh exit with 2, which Claude Code takes
# as blocking (docs/incidents/0053: every tool call was stopped). This is a
# language check, so a syntax error blocks nothing; scripts/check_hooks.py
# finds it in CI. sh -n does not find errors that show only when a line
# runs (a form that dash does not know, for example); they are left to the
# checks before a hook is replaced (docs/development/agent-procedures.md, 8).
sh -n "$0" 2>/dev/null || exit 0

command -v jq >/dev/null 2>&1 || exit 0

# Why tr: a native jq.exe started from Git Bash on Windows turns every LF
# of its output into CRLF (jq manual, --binary), so every CR is removed: a
# CR would make the path or an id never match (docs/incidents/0019).
agent=$(printf '%s' "$input" | jq -r '.agent_id // empty' 2>/dev/null) || exit 0
agent=$(printf '%s' "$agent" | tr -d '\r')
[ -z "$agent" ] || exit 0
transcript=$(printf '%s' "$input" | jq -r '.transcript_path // empty' 2>/dev/null) || exit 0
transcript=$(printf '%s' "$transcript" | tr -d '\r')
[ -n "$transcript" ] && [ -f "$transcript" ] || exit 0
key=$(printf '%s' "$input" | jq -r '.session_id // "unknown"' 2>/dev/null) || exit 0
# Only safe characters in the file name.
key=$(printf '%s' "$key" | tr -cd 'A-Za-z0-9_-')
[ -n "$key" ] || key=unknown

# Why a directory of the user's own: /tmp is shared by every user on Linux.
uid=$(id -u 2>/dev/null) && [ -n "$uid" ] || exit 0
dir="${XDG_RUNTIME_DIR:-${TMPDIR:-${TEMP:-/tmp}}}/flying-microwave-$uid"
(umask 077 && mkdir -p "$dir") 2>/dev/null
[ -d "$dir" ] && [ ! -h "$dir" ] && [ -O "$dir" ] 2>/dev/null && chmod 700 "$dir" 2>/dev/null || exit 0
state="$dir/japanese-note-$key.ids"

# One line per message that has a tool call and English text, oldest first:
# the message id, a tab, and the start of the English text (the whole text,
# or the first English sentence). Why tail: the transcript of a long
# session is tens of megabytes, and the messages of the last calls are
# among its last entries. fromjson? skips a line that is being written. A
# jq without regex support fails here, and then nothing is blocked.
found=$(tail -n 200 "$transcript" 2>/dev/null | jq -Rnr '
  reduce (inputs | fromjson? | select(type == "object" and .type == "assistant" and (.message | type) == "object" and (.message.id | type) == "string")) as $x
    ({order: [], m: {}};
     $x.message.id as $id
     | (if .m[$id] == null then .order += [$id] | .m[$id] = {text: [], think: [], tool: false} else . end)
     | .m[$id].text += [$x.message.content[]? | select(type == "object" and .type == "text") | .text | strings]
     | .m[$id].think += [$x.message.content[]? | select(type == "object" and .type == "thinking") | .thinking | strings]
     | .m[$id].tool = (.m[$id].tool or any($x.message.content[]?; type == "object" and .type == "tool_use")))
  | . as $s
  | $s.order[]
  | . as $id
  | $s.m[$id]
  | select(.tool)
  | (.text | join("\n")) as $t
  | (.think | join("\n")) as $k
  | def japanese: test("[\\p{Hiragana}\\p{Katakana}\\p{Han}]");
    def english: test("[A-Za-z]") and (japanese | not);
    # docs/incidents/0052: the sentences with four or more English words and
    # no Japanese. Code blocks, backquoted parts and table rows (lines that
    # start with a bar) are left out. A line is split after a full stop, an
    # exclamation or a question mark and the spaces after it, after the
    # ideographic full stop and the fullwidth exclamation and question marks
    # (U+3002, U+FF01, U+FF1F), and between a full stop, an exclamation or a
    # question mark and a Japanese character. A word is a part between spaces
    # made only of Latin letters, after an opening parenthesis or a double
    # quote and before a closing one or a punctuation mark, if any: paths,
    # identifiers, options and URLs are not words.
    def words: [splits("\\s+") | select(test("^[(\"]*[A-Za-z]+[.,:;!?)\"]*$"))] | length;
    def english_sentences:
      gsub("```[\\s\\S]*?```"; "\n") | gsub("`[^`\\n]*`"; " ")
      | [splits("\n")
         | select(test("^\\s*[|]") | not)
         | gsub("(?<p>[.!?])\\s+"; "\(.p)\n")
         | gsub("(?<p>[\\x{3002}\\x{FF01}\\x{FF1F}])"; "\(.p)\n")
         | gsub("(?<p>[.!?])(?<j>[\\p{Hiragana}\\p{Katakana}\\p{Han}])"; "\(.p)\n\(.j)")
         | splits("\n")
         | select((japanese | not) and words >= 4)];
    if ($t | length) > 0 then
      (if ($t | english) then $t else ($t | english_sentences | first // empty) end) as $e
      | [$id, "text", ($e | gsub("\\s+"; " ") | ltrimstr(" ") | .[0:80])]
    else
      # docs/incidents/0037: a note shown to the maintainer was missing from
      # the transcript, and only the thinking of the same message held it.
      select($k | english) | [$id, "thinking", ($k | gsub("\\s+"; " ") | .[0:80])]
    end
  | @tsv' 2>/dev/null) || exit 0
found=$(printf '%s' "$found" | tr -d '\r')
[ -n "$found" ] || exit 0

tab=$(printf '\t')
printf '%s\n' "$found" | while IFS="$tab" read -r id kind snippet; do
  id=$(printf '%s' "$id" | tr -cd 'A-Za-z0-9_-')
  [ -n "$id" ] || continue
  grep -Fxq -- "$id" "$state" 2>/dev/null && continue
  # Without the record the same message would be reported at every call.
  { printf '%s\n' "$id" >> "$state"; } 2>/dev/null || break
  if [ "$kind" = thinking ]; then
    # English thinking is allowed (AGENTS.md, language rules), so the call
    # is not stopped: the agent is only asked to check what it showed.
    jq -cn --arg context "ツールを呼んだメッセージ(${id})は、会話の記録に文の塊がなく、考える過程が英語だけでした(「${snippet}」)。この呼び出しの前に、画面に表示される文を英語で書いていたら、同じ内容を日本語で書き直してください。書いていなければ、何もしなくて構いません。知らせるのは、このメッセージについて1回だけです(docs/incidents/0037)。" \
      '{hookSpecificOutput: {hookEventName: "PreToolUse", additionalContext: $context}}'
  else
    jq -cn --arg reason "ツールを呼ぶ前に書いた文「${snippet}」に日本語が含まれていません。この文はメンテナーに表示されたため、同じ内容を日本語で書き直してから、もう一度呼び出してください。この文について書き直しを求めるのは、この1回だけです(AGENTS.mdの言語ルールの原則。docs/incidents/0018、0022、0052)。" \
      '{hookSpecificOutput: {hookEventName: "PreToolUse", permissionDecision: "deny", permissionDecisionReason: $reason}}'
  fi
  break
done
exit 0
