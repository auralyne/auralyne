"""Safety gate: allow / confirm / deny every command before it runs.

Order of checks:
1. Hard deny rules (dangerous shell text, typing into a terminal like `sudo`,
   a typed Freefall agent with its checks off). Typing a Freefall command
   that starts an agent asks.
2. Always-confirm rules (key combos that delete files, quit an app or close
   a window or tab, send shortcuts, typed text with a line break: it presses Return mid-text, which can send
   a message).
3. Decider `risk` score for mutating commands, with a timeout; the offline
   heuristic answers if the decider is slow or fails. The question asks only
   about irreversible, high-risk actions: sending a message or email,
   deleting, purchases and payments, entering credentials. Everything else
   (holds, drags, pastes, ordinary clicks and typing) runs
   without a prompt.
4. Floor: a target element whose own name is a risky word (button "Delete
   selected", "Send", "Submit", "Pay") asks even on a low score, since the
   decider's score for the same press varies from call to call. The brain
   passes what the action lands on (`targets`): the table element under a
   pixel click, a drop or the pointer for hold/release mouse, and the
   focused element for Space and Return. A button in a dialog whose text is
   risky asks too, unless it backs out (Cancel). Without a table only the
   score and the client-reported focus apply.
A low risk score never overrides rules 1-2 or the floor.

Fast path (`fast_path=True`, the default): a first tier that answers in
only for what cannot send, delete, pay or sign in. It applies after rules 1-2
and only to element commands on an ordinary named text field (text field or
search field) of the accessibility table:
- `press #N` on it, which only moves focus;
- `type #N "..."` of one plain line into it.
Pixel clicks and pixel typing never take it. Never with a key or mouse
button held (chords), never for text with a line break, control or format
character, never for text areas (documents, terminals, editors), combo
boxes, password fields, unnamed elements, elements in a dialog, or a name,
label, placeholder, help or id that `fast_name_ok` does not clear (a risk
word, a credential, payment, identity or recovery stem in any language of
the lists, digits, or a script it does not cover). The name floor must be
empty too. Everything else takes the normal path.

`confirmations=False` (the user turned confirmations off) turns every
`confirm` into `allow`, except quit and close shortcuts (CLOSE_COMBOS),
which still ask; deny rules still apply.

`platform` is the client's OS (session.create; None: the brain's own OS).
On Windows and Linux, Shift+Delete confirms and ctrl navigation combos skip
the risk check; the Windows shell deny rules apply to a Windows client.

In dry-run nothing is injected, so `confirm` verdicts are reported as
"would ask" and the run continues. In live mode the user is asked in the
terminal and a missing answer counts as "no".
"""

from __future__ import annotations

import asyncio
import bisect
import math
import re
import time
import unicodedata
from dataclasses import dataclass
from typing import Awaitable, Callable, Iterable, Sequence

from ..commands import (
    Command,
    command_element,
    describe_command,
    element_describe,
    element_dialog,
    element_name,
    element_names,
    quote,
)
from ..decide import base as q
from ..decide.base import Answer, Decider, MalformedDecision
from ..decide.local import BACKS_OUT, LocalDecider, normalize, readings, risky
from ..platforms import resolve_platform
from ..types import Frame
from .terminal import ask_line

# Running a script straight from the network, however it is spelled:
# - piped into a shell later on the same line (`curl x | sh`, `| /bin/bash`,
#   `| tee f | sh`), also behind a wrapper (`| env -i sh`, `| xargs sh`,
#   `| nohup bash`, `| (sh)`, `| $SHELL`) or through output process
#   substitution (`curl x > >(sh)`, `curl -o >(bash) x`);
# - handed to a shell, eval or source through $(...), `...`, <(...) or zsh's
#   =(...), wherever the fetch sits inside it (`sh -c "$(curl x)"`,
#   `sh -c "$(echo; curl x)"`, `bash <(exec curl x)`, `zsh =(curl x)`).
# The shell name ends at a word boundary, so checking a download
# (`curl x | shasum`) is not denied. The pipe scan stops at a line break, so
# prose or a Markdown table that mentions curl and bash on different lines is
# not denied (a trailing `\` continues the line: normalize_for_deny joins it),
# and an empty pipe segment (`| curl | 8.4 | | bash |`, a one-line table) is
# not a pipe into bash.
# Cost: the pipe scan stops at the next curl/wget (whose own match covers the
# rest), and the substitution scan stops at the next shell word and skips
# whole $(...) groups, so text is not rescanned from many starts. The
# whitespace after the pipe is possessive (`\s*+`, Python 3.11+): the target
# never starts with whitespace, so giving some back cannot help, and without
# it `curl x | ` plus 1,991 spaces tried every split between this `\s*` and
# the target's own, about 0.7 s (now under 1 ms). The slowest input found
# (`sh$(` repeated, every group left open) takes about 10-12 ms at the
# 2,000-character `type` cap (Apple M-series, Python 3.11 and 3.13).
_SHELL = r"(?:(?:ba|z|da|k|a|c|tc|mk|ya)?sh|fish)\b"
_FETCH = r"\b(?:curl|wget)\b"
# Script interpreters. After a pipe they run the fetched text when they read
# their program from stdin: no argument at all (`curl x | python3`, `|
# perl`, `| osascript`), or a stdin marker after the options (`-`,
# `/dev/stdin`, `/dev/fd/0`, also after `--`), whatever follows it: the
# installers' `curl -sSL x | python3 - --version 1.8.0`, `| perl -
# App::cpanminus`, `| pwsh -NoProfile -`. An inline program (-c, -e, -m,
# -r, -Command, -File) or a script file makes the fetched text data
# (`curl x | python3 -m json.tool`, `curl x | python3 parse.py`, `curl x |
# perl -pe 's/a/b/'`). A bare interpreter counts only at the end of the
# command (end of line, `;`, `&`, `&&`, `)`), never before `|` or `>`, so a
# Markdown table (`| curl | python |`) or prose (`curl | python3 >= 3.11`)
# is not a pipe into Python.
_INTERP = r"(?:python[0-9.]*|perl[0-9.]*|ruby|node(?:js)?|php[0-9.]*|osascript)\b"
_PS = r"(?:pwsh|powershell)(?:\.exe)?\b"
_STDIN = r"(?:-|/dev/stdin|/dev/fd/0|/proc/self/fd/0)(?=\s|$|[;&|)])"
_END = r"(?=\s*+(?:[;&|)#\r\n]|[0-9]*+>(?!=)|$))"
_STDIN_INTERP = (
    rf"{_INTERP}(?:\s++(?:-(?![a-z0-9]*[cemrp])[a-z0-9]++|--(?!eval|print|command)[\w-]++))*+"
    rf"(?:(?:\s++--)?\s++{_STDIN}|{_END})"
    rf"|{_PS}(?:\s++-(?!(?:c|command|commandwithargs|cwa|e|ec|encodedcommand|f|file)\b)\w++"
    r"(?:\s++(?!-)[^\s;&|()<>]++)?)*+"
    rf"(?:\s++(?:-(?:c|command|f|file)\s++)?{_STDIN}|{_END})"
)
# Programs that run the command after them: `| env -i sh`, `| xargs -0 sh -c`,
# `| arch -arm64 sh`, `| flock /tmp/l sh`.
_WRAP = (
    r"(?:env|command|exec|nohup|xargs|busybox|nice|setsid|time|stdbuf|timeout|sudo|doas|"
    r"caffeinate|unbuffer|arch|ionice|chrt|flock)"
)
_PIPE = r"(?<!\|)(?<!\|\s)\|(?!\|)&?"
# The path before a wrapper or shell: anything up to its last /, except
# whitespace and shell operators (`~/sh`, `a@b/sh`, `$HOME/bin/bash`, a soft
# hyphen inside a directory name).
_PATH = r"[^\s|;&()<>`]*/"
# What runs the fetched text, after any number of opening brackets (`|
# ((sh))`): a shell, "$SHELL", an interpreter reading stdin, `source
# /dev/stdin`, a quoted path with spaces ("/my dir/sh"), or a substitution
# that names a shell (`` `which sh` ``, `$(command -v bash)`); and a
# command name that is a glob (`/bin/s?`, `/bin/[b]ash`), right after the
# pipe or after a wrapper and its options, numbers and paths (`| nohup
# /bin/s?`, `| flock /l /bin/s?`), not after another word (`| xargs ls
# *.txt`).
_TARGET = (
    r"(?:[({]\s*+)*+"
    rf"(?:(?:(?:{_PATH})?{_WRAP}\b[^|;&()\r\n]*?\s)?"
    rf"(?:(?:{_PATH})?{_SHELL}|[\"']?\$\{{?SHELL\b"
    r"|(?:source|\.)\s++(?:/dev/stdin|/dev/fd/0|/proc/self/fd/0|-)(?=\s|$|[;&|)])"
    rf"|\"[^\"\r\n]*/{_SHELL}\"|'[^'\r\n]*/{_SHELL}'"
    rf"|(?:`|\$\()[^`)|;&\r\n]*?\b{_SHELL})"
    rf"|(?:(?:{_PATH})?{_WRAP}\b(?:\s++(?:-[^\s]++|[0-9.]++|(?!-)[^\s/|;&()]*+/[^\s]*+))*\s++)?"
    rf"(?:{_PATH})?[\w.-]*+(?:[?*]|\[[^\]\s/]++\])[\w.?*\[\]-]*+(?=\s|$|[;&|)]))"
)
# An interpreter reading stdin after a pipe from a fetch that has an
# argument of its own (`curl x | ruby`, not the prose `curl or wget | ruby`).
_INTERP_TARGET = (
    r"(?:[({]\s*+)*+"
    rf"(?:(?:{_PATH})?{_WRAP}\b[^|;&()\r\n]*?\s)?(?:{_PATH})?(?:{_STDIN_INTERP})"
)
_OPEN = r"(?:\$\(|<\(|(?<![\w\]])=\(|`)"
_STARTER = rf"(?:\b{_SHELL}|\beval\b|\bsource\b|(?:^|(?<=[\s;&|(]))\.(?=\s))"
# An interpreter whose program is the fetch: a substitution as its first
# argument after options, or as the program of -c, -e, -r, -Command
# (`python3 <(curl x)`, `python3 -c "$(curl x)"`, `node -e "$(curl x)"`),
# also fed to stdin, the program it reads with no script argument
# (`python3 <<< "$(curl x)"`, `python3 - < <(curl x)`), as for shells.
# `python3 -m json.tool <(curl x)` and `python3 parse.py <(curl x)` read the
# fetch as data, and so does `python3 parse.py < <(curl x)`.
# Blanks or a redirection come before the substitution, so the closing `
# of inline code (`python3` and curl) opens nothing.
# Not right after "-": an option token (`-python3`) is never a start, so
# one start's options never run over the next (`python3 -` repeated grew
# with the square of the length).
_INTERP_RUNS = rf"(?<!-)\b(?:{_INTERP}|{_PS})(?:\s++-[\w-]++)*+(?:\s++-(?=\s))?(?:\s*+(?:<<<|<)\s*+|\s++)[\"']?{_OPEN}[^)`]*?{_FETCH}"
# Between the shell word and the substitution: no ; & | or line break outside
# a $(...) group, and no second shell word (its own match starts there).
_BETWEEN = (
    rf"(?:(?!{_OPEN}|{_STARTER})[^;&|\r\n]"
    r"|(?:\$\(|<\(|(?<![\w\]])=\()[^)]*+\)|`[^`]*+`)*?"
)
_REMOTE_SCRIPT = (
    rf"{_FETCH}(?:(?!{_FETCH})[^\r\n])*?(?:{_PIPE}|>\()\s*+{_TARGET}"
    rf"|{_STARTER}{_BETWEEN}{_OPEN}[^)`]*?{_FETCH}"
    rf"|{_FETCH}\s++[^|\s](?:(?!{_FETCH})[^\r\n])*?(?:{_PIPE}|>\()\s*+{_INTERP_TARGET}"
    rf"|{_INTERP_RUNS}"
)
DENY_TEXT = re.compile(
    r"(rm\s+-[a-z]*r[a-z]*f|rm\s+-[a-z]*f[a-z]*r|\bsudo\b|\bmkfs\b|\bdd\s+if=|:\(\)\s*\{|"
    rf"{_REMOTE_SCRIPT}|\bdiskutil\s+erase|csrutil\s+disable)",
    re.I | re.M,
)
# Match command positions (including shell wrappers and pipelines) instead
# of blocking ordinary prose such as "please format the report". The path
# before the command is anything up to its last \ or /, except whitespace,
# shell operators, quotes and a colon after the drive (`%windir%\x\del`, a
# soft hyphen in a folder name; a URL such as https://e.x/del is not a path),
# and may start at a PowerShell environment variable (`$env:windir\system32\del`,
# `${env:windir}\del`).
# A shell is cmd, powershell or pwsh (also quoted or at a quoted path:
# `"C:\Windows\System32\cmd.exe" /c del`), %COMSPEC% or $env:ComSpec, with
# switches attached or apart (`cmd/c del`, `cmd /s/c del`, `cmd /v:on /c
# del`). A switch is never one of the command words, so `cmd /c /del x`
# reads /del as a path to del. The switches and the whitespace after them
# are possessive: what follows never starts with whitespace, so `cmd` plus
# 1,996 spaces, or `cmd/c` repeated, cannot try every split (they once took
# about 0.5 s).
# Invoke-Expression may take its argument in parentheses (`iex(iwr x)`,
# `IEX(New-Object Net.WebClient).DownloadString(x)`) or follow an assignment
# (`$x = iex (irm x)`), and a script block made from text runs it
# (`& ([scriptblock]::Create((irm x)))`).
_WIN_COMMANDS = (
    r"(?:del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher|remove-item|ri|rm|clear-disk|"
    r"initialize-disk|format-volume|remove-partition|remove-volume|stop-computer|restart-computer|stop-process|"
    r"invoke-expression|iex|format|sc|reg|vssadmin|wmic)(?:\.exe|\.com)?\b"
)
# PowerShell reads a switch after -, / or a dash look-alike (en dash, em
# dash, horizontal bar). Some of its switches take a value
# (`-ExecutionPolicy Bypass`, `-w hidden`, `-Verb RunAs`); only those take
# one here, so in `-File build.ps1 -e prod` the -e belongs to the script.
_PS_DASH = "[-/–—―]"
_PS_VALUED = (
    r"(?:ep|ex\w*+|w\w*+|v\w*+|o\w*+|if|inp\w*+|psc\w*+|config\w*+|custom\w*+|settings\w*+)"
    r"""\s++(?:"[^"\r\n]*+"|'[^'\r\n]*+'|[^\s;&|()<>"'/-][^\s;&|()<>"']*+)"""
)
# Between a shell and its switches may stand what Start-Process passes on:
# quotes, commas and @( (`Start-Process cmd -ArgumentList '/c del x'`,
# `saps powershell @('-c', 'Remove-Item x')`).
_ARGS_SEP = r"""[\s'",@(]"""
_WIN_SHELL = (
    r"(?:(?:\b(?:cmd|powershell|pwsh)(?:\.exe)?|%comspec%|\$env:comspec\b|\$\{env:comspec\})\"?"
    rf"(?:(?:{_ARGS_SEP}*+(?:-{_PS_VALUED}|[/-](?!{_WIN_COMMANDS})[\w:]++))++\s*+"
    rf"|(?:{_ARGS_SEP}*+[/-][\w:]++)++\s++|\s++))"
)
# Start-Process (also saps, and cmd's start) as the command starts the
# program named after its own switches: -FilePath, -Verb RunAs, -WindowStyle
# Hidden, /b, /min, /d dir, a "title" (`start /b powershell -enc x`). Only
# as a command, so "please start rm work" in prose is not one.
# A command position may also hold invisible marks before the command
# (_INVISIBLE_MARKS), as in "\u200bdel C:\x".
_WIN_START_WORD = (
    r"""(?:start-process|saps|start)\b"""
    r"""(?:\s++(?:[-/](?:verb|wi\w*+|wo\w*+|cr\w*+|red\w*+|d)\s++(?:"[^"\r\n]*+"|'[^'\r\n]*+'|[^\s;&|()<>"'/-][^\s]*+)"""
    r"""|[-/][\w:]++|"[^"\r\n]*+"))*+\s++['"]?"""
)
_WIN_START = rf"(?:{_WIN_START_WORD})?"
# Start-Process or start also counts after cmd's @ (echo off for the line),
# an assignment ($p = Start-Process ...) and the cmd keywords do, call, else
# and if ... (for /l %i in (1,1,1) do start shutdown /s, if exist x start
# taskkill ...): there the start word itself is required.
_START_AFTER = r"(?:@|=\s*+|\b(?:do|call|else)\s++|\bif\s[^;&|\r\n]{0,256}?\s)"
# PowerShell with an encoded command, which nobody can read before it runs:
# -EncodedCommand in any shortened form (-e, -ec, -en ... -EncodedC), also
# quoted (-"enc") or with its value after a colon (-enc:x), after other
# switches and what Start-Process passes on. A quoted path to it may hold
# spaces ("C:\Program Files\PowerShell\7\pwsh.exe" -enc x).
_PS_ENCODED = rf"""{_PS_DASH}['"]?e(?:c|n(?:c(?:o(?:d(?:ed?\w*+)?)?)?)?)?['"]?(?=[\s'",:])"""
_PS_RUNS_ENCODED = (
    r"""(?:[a-z]:(?:[^"\r\n\\/:]*+[\\/])*+)?"""
    rf"""(?:powershell|pwsh)(?:\.exe)?['"]?{_ARGS_SEP}++"""
    rf"(?:(?!{_PS_ENCODED}){_PS_DASH}(?:{_PS_VALUED}|[\w:]++){_ARGS_SEP}++)*+{_PS_ENCODED}"
)
# Turning Microsoft Defender off or excluding paths from it: Set-MpPreference
# with a -Disable... switch (or its d... alias: -drtm) set to anything but
# literally $false, false or 0 (2, $x, ([bool]1) and 01 all turn it off), or
# an -Exclusion... list, and Add-MpPreference -Exclusion....
# -DisableRealtimeMonitoring $false turns it back on (and asks); -Debug and
# -DefinitionUpdatesChannel are not switches that turn it off (but the
# alias -demsc, DisableEmailScanning, is).
_DEFENDER_OFF = (
    r"(?:set|add)-mppreference\b[^;&|\r\n]*?\s[-–—―]"
    r"(?:exclusion\w*+|d(?!e[bf])\w*+(?!(?::|\s++)['\"]?(?:\$false|false|0)['\"]?(?=[\s;&|)]|$)))"
)
# Invisible marks, as regular expression escapes: the format characters
# decide/local.py drops (soft hyphen, zero-width characters, direction
# marks, variation selectors) and combining marks.
_INVISIBLE_MARKS = (
    r"\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u202a-\u202e"
    r"\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\u0300-\u036f\u1ab0-\u1aff\u1dc0-\u1dff\u20d0-\u20ff\ufe20-\ufe2f"
)
_MARKS = re.compile(f"[{_INVISIBLE_MARKS}]")
WINDOWS_DENY_TEXT = re.compile(
    rf"""(?:(?:^|[;&|({{'\r\n"]|{_WIN_SHELL})(?:\s|[{_INVISIBLE_MARKS}])*+{_WIN_START}"""
    rf"""|{_START_AFTER}{_WIN_START_WORD})"""
    r"""
        @?(?:(?:[a-z]:|\$env:\w++|\$\{env:\w++\})?[^\s;&|(){}<>'":]*[\\/])?
        (?:
            (?:del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher\s+/w|
               remove-item|ri|rm|clear-disk|initialize-disk|format-volume|remove-partition|
               remove-volume|stop-computer|restart-computer|stop-process|invoke-expression|iex)
               (?:\.exe)?(?=[\s/;"']|$)
          | (?:invoke-expression|iex)\s*+\(
          | \[scriptblock\]::create\s*+\(
          | format(?:\.com|\.exe)?\s+(?:[a-z]:|/)
          | sc(?:\.exe)?\s+delete\b
          | reg(?:\.exe)?\s+(?:delete|import|restore)\b
          | vssadmin(?:\.exe)?\s+delete\b
          | wmic(?:\.exe)?\s++shadowcopy\b[^;&|\r\n]*?\bdelete\b
          | """
    + _PS_RUNS_ENCODED
    + r"""
          | """
    + _DEFENDER_OFF
    + r"""
        )
      | =\s*+(?:invoke-expression|iex)(?=[\s(])""",
    re.I | re.X,
)
# main's WINDOWS_DENY_TEXT before the round-two Windows changes, kept as it
# was: tests check that the gate never denies less than it except where a
# Defender change asks or start sits inside a sentence.
WINDOWS_DENY_TEXT_V1 = re.compile(
    r"""(?:^|[;&|({'\r\n"]|(?:(?:\b(?:cmd|powershell|pwsh)(?:\.exe)?|%comspec%|\$env:comspec\b|\$\{env:c"""
    r"""omspec\})\"?(?:(?:[\s'",@(]*+(?:-(?:ep|ex\w*+|w\w*+|v\w*+|o\w*+|if|inp\w*+|psc\w*+|config\w*+|cu"""
    r"""stom\w*+|settings\w*+)\s++(?:"[^"\r\n]*+"|'[^'\r\n]*+'|[^\s;&|()<>"'/-][^\s;&|()<>"']*+)|[/-](?!"""
    r"""(?:del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher|remove-item|ri|rm|clear-"""
    r"""disk|initialize-disk|format-volume|remove-partition|remove-volume|stop-computer|restart-computer"""
    r"""|stop-process|invoke-expression|iex|format|sc|reg|vssadmin|wmic)(?:\.exe|\.com)?\b)[\w:]++))++\s"""
    r"""*+|(?:[\s'",@(]*+[/-][\w:]++)++\s++|\s++))|\b(?:start-process|saps|start)(?:\s++-f\w*+)?\s++['"]"""
    r"""?)\s*+"""
    "\n"
    r"""        @?(?:(?:[a-z]:|\$env:\w++|\$\{env:\w++\})?[^\s;&|(){}<>'":]*[\\/])?"""
    "\n"
    r"""        (?:"""
    "\n"
    r"""            (?:del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher\s+/w|"""
    "\n"
    r"""               remove-item|ri|rm|clear-disk|initialize-disk|format-volume|remove-partition|"""
    "\n"
    r"""               remove-volume|stop-computer|restart-computer|stop-process|invoke-expression|iex)"""
    "\n"
    r"""               (?:\.exe)?(?=[\s/;"']|$)"""
    "\n"
    r"""          | (?:invoke-expression|iex)\s*+\("""
    "\n"
    r"""          | \[scriptblock\]::create\s*+\("""
    "\n"
    r"""          | format(?:\.com|\.exe)?\s+(?:[a-z]:|/)"""
    "\n"
    r"""          | sc(?:\.exe)?\s+delete\b"""
    "\n"
    r"""          | reg(?:\.exe)?\s+(?:delete|import|restore)\b"""
    "\n"
    r"""          | vssadmin(?:\.exe)?\s+delete\b"""
    "\n"
    r"""          | wmic(?:\.exe)?\s++shadowcopy\b[^;&|\r\n]*?\bdelete\b"""
    "\n"
    r"""          | (?:powershell|pwsh)(?:\.exe)?['"]?[\s'",@(]++(?:(?![-/–—―]e(?:c|n(?:c(?:o(?:d(?:ed?"""
    r"""\w*+)?)?)?)?)?(?=[\s'",]))[-/–—―](?:(?:ep|ex\w*+|w\w*+|v\w*+|o\w*+|if|inp\w*+|psc\w*+|config\w*+"""
    r"""|custom\w*+|settings\w*+)\s++(?:"[^"\r\n]*+"|'[^'\r\n]*+'|[^\s;&|()<>"'/-][^\s;&|()<>"']*+)|[\w:"""
    r"""]++)[\s'",@(]++)*+[-/–—―]e(?:c|n(?:c(?:o(?:d(?:ed?\w*+)?)?)?)?)?(?=[\s'",])"""
    "\n"
    r"""          | (?:set|add)-mppreference\b[^;&|\r\n]*?\s[-–—―](?:d\w*+|exclusion\w*+)"""
    "\n"
    r"""        )"""
    "\n"
    r"""      | =\s*+(?:invoke-expression|iex)(?=[\s(])""",
    re.I | re.X,
)


def windows_deny_v1(text: str) -> bool:
    """windows_deny with WINDOWS_DENY_TEXT_V1."""
    if WINDOWS_DENY_TEXT_V1.search(text):
        return True
    return "^" in text and bool(WINDOWS_DENY_TEXT_V1.search(_CARET.sub("", _CMD_QUOTE_CARET.sub(r"\1", text))))


# Changes that lower Microsoft Defender's protection without turning it off
# ask on a Windows client: any other Set-MpPreference or Add-MpPreference
# (-MAPSReporting 0, -PUAProtection 0, -EnableControlledFolderAccess
# Disabled, -SubmitSamplesConsent NeverSend, the ...ThreatDefaultAction Allow
# switches, -AttackSurfaceReductionOnlyExclusions,
# -ControlledFolderAccessAllowedApplications), its registry policy keys
# through reg add, Set-ItemProperty or New-ItemProperty, its WMI or CIM class
# MSFT_MpPreference, and stopping or reconfiguring its service WinDefend.
WINDOWS_ASK_TEXT = re.compile(
    r"\b(?:set|add)-mppreference\b"
    r"|\breg(?:\.exe)?\s++add\b[^;&|\r\n]*windows\s*+defender"
    r"|\b(?:set|new)-itemproperty\b[^;&|\r\n]*windows\s*+defender"
    r"|\bmsft_mppreference\b"
    r"|\bsc(?:\.exe)?\s++(?:stop|config|delete)\s++windefend\b"
    r"|\b(?:stop|set|suspend)-service\b[^;&|\r\n]*\bwindefend\b"
    r"|\bnet(?:\.exe)?\s++stop\s++windefend\b",
    re.I,
)
DEFENDER_REASON = "changes Microsoft Defender's protection"


def _windows_search(rx: re.Pattern, text: str) -> bool:
    """rx on the raw text and again without cmd.exe's ^ escapes; then the
    same without invisible marks (_INVISIBLE_MARKS), which can sit inside a
    word: "c\u00adall start diskpart" reads as call start diskpart."""
    for t in (text, _MARKS.sub("", text)) if _MARKS.search(text) else (text,):
        if rx.search(t) or ("^" in t and rx.search(_CARET.sub("", _CMD_QUOTE_CARET.sub(r"\1", t)))):
            return True
    return False


# main's pattern without its Defender arm (WINDOWS_DENY_TEXT now has the
# Defender rules): Start-Process, saps and start anywhere, as main read
# them. windows_deny denies on it unless prose_start(text), so the gate is
# laxer than main only on start inside a sentence and on Defender changes
# that ask.
_DEFENDER_ARM_V1 = "\n          | (?:set|add)-mppreference\\b[^;&|\\r\\n]*?\\s[-–—―](?:d\\w*+|exclusion\\w*+)"
if WINDOWS_DENY_TEXT_V1.pattern.count(_DEFENDER_ARM_V1) != 1:
    raise RuntimeError("WINDOWS_DENY_TEXT_V1 lost its Defender arm")
WINDOWS_DENY_TEXT_ANYWHERE = re.compile(WINDOWS_DENY_TEXT_V1.pattern.replace(_DEFENDER_ARM_V1, ""), re.I | re.X)
# Characters prose may hold besides letters, digits and whitespace.
_PROSE_CHARS = frozenset(".,!?'-:\\/")
# Words after which start is a command, not prose: start itself, saps,
# Start-Process, PowerShell's return, throw and exit, cmd's call, do, else
# and if, and Git Bash's then, elif, time, exec, nohup, env, command and
# winpty.
_NOT_PROSE_BEFORE_START = frozenset(
    (
        "start",
        "saps",
        "start-process",
        "return",
        "throw",
        "exit",
        "call",
        "do",
        "else",
        "if",
        "then",
        "elif",
        "time",
        "exec",
        "nohup",
        "env",
        "command",
        "winpty",
    )
)


def _prose_word_before_start(word: str) -> bool:
    """The word before a start in prose: it holds a letter and, without
    trailing punctuation, is not one of _NOT_PROSE_BEFORE_START ("," "!"
    "." or a /x switch hold no letter)."""
    has_letter = any(ch.isalnum() and ch != "_" and not ch.isdecimal() for ch in word)
    return has_letter and word.rstrip(".,!?:'") not in _NOT_PROSE_BEFORE_START


def prose_start(text: str) -> bool:
    """start inside a sentence ("Please start rm work on the branch"), where
    main's start-anywhere rule denied: only letters and digits (any script),
    whitespace and . , ! ? ' - : \\ / once invisible marks are dropped and
    the long s and Kelvin sign read as s and k, no word `if`, and every start
    word on its own: after whitespace (not glued to a , ; = or other mark, as
    in ",start", which cmd runs) and after a word that holds a letter and is
    not a command keyword (`start start del`, `return start shutdown`,
    `then start x`, `, start x` and `. start x` stay commands)."""
    t = _MARKS.sub("", text).replace("\u017f", "s").replace("\u212a", "k")
    if not all(ch.isspace() or ch in _PROSE_CHARS or (ch.isalnum() and ch != "_") for ch in t):
        return False
    low = t.lower()
    if "if" in re.findall(r"[^\W_]+", low):
        return False
    words = low.split()
    found = False
    for k, word in enumerate(words):
        i = word.find("start")
        while i >= 0:
            end = i + 5
            if (i == 0 or not word[i - 1].isalnum()) and (end == len(word) or not word[end].isalnum()):
                found = True
                if i > 0 or k == 0 or not _prose_word_before_start(words[k - 1]):
                    return False
            i = word.find("start", end)
    return found


def windows_asks(text: str) -> bool:
    """WINDOWS_ASK_TEXT, read as windows_deny reads text."""
    return _windows_search(WINDOWS_ASK_TEXT, text)


# Two more Windows checks next to WINDOWS_DENY_TEXT; they only add denies.
# WINDOWS_DENY_COMMAND reads command positions the way cmd splits words
# (, ; = and switches attached to the shell), the value of `set NAME=` and a
# command after `call`; WINDOWS_DENY_LAUNCH reads shell launches from any
# powershell, pwsh, cmd or %COMSPEC% word. Both run on the raw text and on
# normalize_windows_for_deny's texts (windows_deny_texts).
# What runs: an optional drive and folder, then the command.
_WIN_COMMAND = r"""
        @?(?:(?:[a-z]:)?[\\/\w.-]*[\\/])?
        (?:
            (?:del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher\s+/w|
               remove-item|ri|rm|clear-disk|initialize-disk|format-volume|remove-partition|
               remove-volume|stop-computer|restart-computer|stop-process|invoke-expression|iex)
               (?:\.exe)?(?=[\s/;&"']|,(?=[a-z]:|[\\/.%"'])|$)
          | (?:invoke-expression|iex)\(
          | format(?:\.com|\.exe)?\s+(?:[a-z]:|/)
          | sc(?:\.exe)?\s+delete\b
          | reg(?:\.exe)?\s+(?:delete|import|restore)\b
          | vssadmin(?:\.exe)?\s+delete\b
          | (?:powershell|pwsh)(?:\.exe)?\s+(?:-\w+\s+)*-e(?:nc(?:odedcommand)?)?\s
        )"""
# The switches before the command read one way and are matched possessively:
# a switch never starts where the command could. A run of them also stops at
# a switch that is itself a shell word (/cmd, -pwsh): that word starts its own
# match with the same switches, so nothing is lost, and each switch is read
# once instead of once per earlier shell word. Without both, "/cmd " repeated
# to the type cap took about 60 ms.
# cmd also splits words at , ; and =, and reads a switch right after its
# name (`cmd/c del x`, `cmd,/c del x`).
# Besides those, a command position is the value of `set NAME=`: cmd runs it
# back with %NAME% (`set x=del&& call %x% C:\foo`). cmd's `call` may come
# before the command.
# Possessive: a run of whitespace, commas, semicolons or equals signs is read
# once. What follows (a switch, the command, or more whitespace that \s*+
# reads anyway) never starts with one of those characters, so giving one
# back never finds a match, and backtracking through a long run of U+2028
# after `powershell` took 44 ms at the type cap.
_WIN_GAP = r"""(?:[\s,;=]++|(?=/\w+\s))"""
WINDOWS_DENY_COMMAND = re.compile(
    r"""(?:^|[;&|({'\r\n"]|\b(?:cmd|powershell|pwsh)(?:\.exe)?"""
    + _WIN_GAP
    + r"""(?:(?![/-](?:cmd|powershell|pwsh)\b|"""
    + _WIN_COMMAND
    + r""")[/-]\w+\s+)*+"""
    r"""|\bset\s+(?:/[ap]\s+)?["']?[\w.#$@-]+=)\s*+(?:call\s+)?""" + _WIN_COMMAND,
    re.I | re.X,
)
# Shell launches WINDOWS_DENY_COMMAND does not see, in a second pattern so its
# deny set is untouched and the two together only add denies:
# - cmd started through %COMSPEC%, $env:ComSpec or ${env:ComSpec}, optionally
#   quoted (`%COMSPEC% /c del x`, `& $env:ComSpec /c rd /s /q x`), and cmd
#   switches with a value (`cmd /e:on /c del x`);
# - switches that take a value before the command (`powershell -w hidden
#   -ExecutionPolicy Bypass -Command Remove-Item x`, `-w:hidden`, `-w "hidden"`);
# - -EncodedCommand by any prefix PowerShell accepts (-e, -en, -enc, ...) or
#   its alias -ec, after any switches (`powershell -w hidden -enc ...`), from
#   any powershell or pwsh word: bare, at the end of a path (quoted, or under
#   %SystemRoot% or $PSHOME), and after start, call, if, for ... do or any
#   other command, not only at a command position.
# Switches start with -, / or a dash PowerShell also accepts (en dash, em
# dash, horizontal bar). Only switches that take a value (PowerShell's, and
# Start-Process -ArgumentList) take one; a value never starts a new switch or
# a command (`-ea del x` is -ea, then del). The switches read one way and are
# matched possessively, so they never backtrack. A run of them stops at a
# switch that is a shell word of its own kind (-pwsh, /cmd), which starts its
# own match with the same switches. Slowest input found at the
# 2,000-character type cap: see test_windows_launch_check_stays_fast_at_the_type_cap.
_WIN_DASH = "[-/–—―]"
_WIN_ENCODED = r"(?:ec|e(?:n(?:c(?:o(?:d(?:e(?:d(?:c(?:o(?:m(?:m(?:a(?:n(?:d)?)?)?)?)?)?)?)?)?)?)?)?)?)"
# PowerShell switches that take a value, by name, prefix or alias.
_WIN_VALUED = (
    r"(?:w\w*|ex\w*|ep|arg\w*|ve?|ver\w*|in(?:p\w*)?|if|o(?:ut\w*)?|of|conf\w*|psc\w*|"
    r"settings\w*|custom\w*|ea|cp)"
)


# The shell words each launch starts at.
_WIN_PS_WORD = r"""\b(?:powershell|pwsh)(?:\.exe)?["']?"""
_WIN_CMD_WORD = r"""(?:\bcmd(?:\.exe)?|%comspec%|\$\{?env:comspec\}?)["']?"""


def _win_last(shell: str) -> str:
    # A value that ends in this shell word ends the switch run.
    return rf"(?![^\s;&|]*?{shell}\s)"


def _win_valued(value: str, shell: str) -> str:
    r"""A value-taking switch and its value. Spaces and colons separate them,
    and the separator is read once, possessively: `pwsh -w` and 2,000 colons
    took about 70 ms when [\s:]+ and the value both matched a colon. The
    three readings a backtracking separator allowed are spelled out:
    - the value after the separator (`-w hidden`, `-w:hidden`, `-w : hidden`);
    - a separator ending in a colon gives it to a value run (`-w ::x`);
    - a colon that ends the separator's last colon run is the value, and
      what follows is the next switch or the command (`-Verb : -enc ...`).
    A value that ends in a shell word of this launch's kind (`-w "pwsh`)
    ends the run: that word starts its own match with the same switches."""
    return rf"""{_WIN_VALUED}
        (?:[\s:]++(?!{_WIN_DASH}|{_WIN_COMMAND}){_win_last(shell)}(?=\S){value}
          |[\s:]++(?<=[\s:]:){_win_last(shell)}[^\s;&|]*+
          |(?>[\s:]+:)(?=\s))"""


def _win_switches(value: str, shell: str, encoded: bool) -> str:
    # Possessive: once read, the switches are never read another way. A run
    # stops at a switch that is, or whose value ends in, a shell word of this
    # launch's kind (-pwsh, /cmd, -w:pwsh): that word starts its own match
    # with the same switches.
    other = rf"(?!{_WIN_ENCODED}(?:[\s:]|$))\w+" if encoded else r"\w+"
    return rf"""
    (?:(?!{_WIN_DASH}{shell}\s){_WIN_DASH}
        (?:{_win_valued(value, shell)}
         |{other}(?::{_win_last(shell)}[^\s;&|]*+)?)
    \s+)*+"""


_WIN_PLAIN_VALUE = r"[^\s;&|]++"
# A PowerShell value may also be quoted, spaces inside (`-w "hidden"`,
# `-ExecutionPolicy 'Bypass'`). The switches are read both ways, so a quote
# that is not a value (`-Version '/c rd x'`) still denies. A quoted value
# naming PowerShell is not read: that word starts its own match. Nor is one
# that opens with a switch: -ArgumentList '-enc ...' passes it on.
_WIN_QUOTED_VALUE = (
    r"""(?:"(?:(?!\b(?:powershell|pwsh)\b)[^"\r\n])*+"|'(?:(?!\b(?:powershell|pwsh)\b)[^'\r\n])*+')"""
    rf"(?:{_WIN_PLAIN_VALUE})?"
)
_WIN_PS_VALUE = rf"""(?!["']{_WIN_DASH})(?:{_WIN_QUOTED_VALUE}|{_WIN_PLAIN_VALUE})"""
# The encoded switch may open a quoted argument line
# (`Start-Process powershell -ArgumentList '-enc ...'`).
_WIN_PS_TAIL = rf"""(?:["']?{_WIN_DASH}{_WIN_ENCODED}[\s:]|\s*+{_WIN_COMMAND})"""
WINDOWS_DENY_LAUNCH = re.compile(
    # cmd and its switches (/c, /d, /s, /e, /e:on, /v:off, /t:0a), and
    # Start-Process's (-Verb RunAs, -ArgumentList '/c del x'), then the
    # command. A cmd value is never quoted: the quote of -ArgumentList
    # '/c del x' opens the command line.
    rf"""{_WIN_CMD_WORD}{_WIN_GAP}{_win_switches(_WIN_PLAIN_VALUE, _WIN_CMD_WORD, False)}\s*+{_WIN_COMMAND}
        |{_WIN_PS_WORD}\s++{_win_switches(_WIN_PLAIN_VALUE, _WIN_PS_WORD, True)}{_WIN_PS_TAIL}
        |{_WIN_PS_WORD}\s++{_win_switches(_WIN_PS_VALUE, _WIN_PS_WORD, True)}
            {_WIN_PS_TAIL}""",
    re.I | re.X,
)
# Cheap literal checks before the two patterns above, on each reading. A
# match of either pattern ends in a command word other than powershell or
# pwsh, or in an encoded-command switch, which starts with a dash or slash
# and e (-e, -ec, -enc, /e, -EncodedCommand ...): _WIN_COMMAND's PowerShell
# arm needs -e, and WINDOWS_DENY_LAUNCH ends in _WIN_COMMAND or in that
# switch. A match of WINDOWS_DENY_LAUNCH also holds a shell word. Without
# them the patterns are not run.
# Same flags as the patterns, so case folding (the long s, the Kelvin sign)
# reads the same. tests/test_gate_parity_fixture.py checks that every
# fixture text a pattern matches also passes its check.
WIN_COMMAND_WORD = re.compile(
    r"del|erase|rd|rmdir|deltree|diskpart|shutdown|taskkill|bcdedit|cipher|remove-item|ri|rm|clear-disk|"
    r"initialize-disk|format-volume|remove-partition|remove-volume|stop-computer|restart-computer|"
    r"stop-process|invoke-expression|iex|format|sc|reg|vssadmin|[-/–—―]e",
    re.I,
)
WIN_SHELL_WORD = re.compile(r"cmd|comspec|powershell|pwsh", re.I)
# A cmd variable, %name% or %name:~0,0%, and with delayed expansion !name!.
_WIN_VARS = (r"%[A-Za-z_][\w#$@.{}()-]*+(?::[^%\r\n]*+)?%", r"![A-Za-z_][\w#$@.{}()-]*+(?::[^!\r\n]*+)?!")
_WIN_SPLIT_VAR = re.compile("|".join(rf"(?<=[A-Za-z]){v}|{v}(?=[A-Za-z])" for v in _WIN_VARS))
# A command name built from strings and run by the call operator & or the
# dot: & ('Remove'+'-Item') runs Remove-Item.
_PS_STRING = r"""(?:'([\w./-]*+)'|"([\w./-]*+)")"""
_PS_BUILT_CALL = re.compile(rf"""[&.]\s*+\(\s*+({_PS_STRING}(?:\s*+\+\s*+{_PS_STRING})++)\s*+\)""")


def _ps_built_name(match: re.Match[str]) -> str:
    return "& " + "".join(a or b for a, b in re.findall(_PS_STRING, match.group(1)))


def normalize_windows_for_deny(text: str, expand: bool = False) -> str:
    """Undo cmd caret (^) and PowerShell backtick (`) escapes and quote
    splitting for the Windows deny check only; backslashes stay, as they are
    path separators. The gate checks the raw text too, so this only adds denies.
    With expand, also read a command name built from strings and run with
    & or . (`& ('Remove'+'-Item')`) and drop cmd variables inside a word: windows_deny_texts checks that as a third text,
    as it can also remove what made a deny (a %COMSPEC% touching a word)."""
    # cmd joins the next line on after a caret at the end of a line (d^ then
    # el on the next line runs del); a PowerShell backtick there continues
    # the command like a space.
    out = re.sub(r"\^\r?\n", "", text)
    out = re.sub(r"`\r?\n", " ", out)
    if expand:
        out = _PS_BUILT_CALL.sub(_ps_built_name, out)
    # Quotes inside or around a bare word vanish: d"e"l, d""el and 'del' run del.
    out = re.sub(r"""(['"])([\w./-]*)\1""", r"\2", out)
    # cmd drops a caret and PowerShell a backtick before a letter: d^el, Re`move-Item.
    # A caret right after a quote or a slash is a regular expression's anchor
    # (grep "^del", s/^del //) and stays, as in windows_deny, except after
    # cmd /c ", whose quotes cmd strips (cmd /c "^del x").
    out = _CMD_QUOTE_CARET.sub(r"\1", out)
    out = re.sub(r"(?<![\"'/])\^(?=[A-Za-z0-9_.-])|`(?=[A-Za-z0-9_.-])", "", out)
    # A variable inside a word splits it: cmd expands d%x%el (x empty, or a
    # :~0,0 substring) and, with delayed expansion, d!x!el to del. Only a
    # variable touching a letter goes, so %COMSPEC% /c stays for the launch check.
    return _WIN_SPLIT_VAR.sub("", out) if expand else out


def windows_deny_texts(text: str) -> tuple[str, ...]:
    """The texts the Windows deny patterns read: raw, normalized, and
    normalized with strings joined and variables dropped, each once (a text
    equal to an earlier one gives the same answer, so it is not read again:
    at the type cap that halves the time on text with nothing to undo)."""
    normalized = normalize_windows_for_deny(text)
    expanded = normalize_windows_for_deny(text, expand=True)
    return tuple(dict.fromkeys((text, normalized, expanded)))


# cmd.exe drops a ^ before a character: `cmd /c ^del`, `d^el` run del. A ^
# right after a quote or a slash is a regular expression's start anchor
# (grep "^del", findstr "^rm ", Select-String '^rd ', s/^del //), not an
# escape, and stays. After a bracket it is cmd's (`(^del x)` runs del).
_CARET = re.compile(r"(?<![\"'/])\^")
# cmd /c "^del x": cmd strips the quotes around the /c or /k command, then
# reads the ^ as an escape.
_CMD_QUOTE_CARET = re.compile(r"(/[cCkK]\s*+\")\^")


def _windows_caret_reading(text: str) -> str:
    """Public #607's reading: caret and backtick line ends become a space,
    quotes around a bare word go, every cmd ^ goes (as _CARET drops it) and
    a PowerShell backtick before a letter goes. It drops a ^ that
    normalize_windows_for_deny keeps (`rd^ x`, ^`del), so WINDOWS_DENY_TEXT
    reads it as one more text; the other readings stay, so it only adds denies."""
    out = re.sub(r"[\^`]\r?\n", " ", text)
    out = re.sub(r"""(['"])([\w./-]*)\1""", r"\2", out)
    out = _CARET.sub("", _CMD_QUOTE_CARET.sub(r"\1", out))
    return re.sub(r"`(?=[A-Za-z0-9_.-])", "", out)


def windows_deny(text: str) -> bool:
    """WINDOWS_DENY_TEXT on the raw text, and again without cmd.exe's ^
    escapes, as the Unix check drops a backslash before a letter, and the
    same without invisible marks (_windows_search); or main's start-anywhere
    reading (WINDOWS_DENY_TEXT_ANYWHERE) unless start sits in prose. Then
    WINDOWS_DENY_TEXT on _windows_caret_reading, and WINDOWS_DENY_COMMAND and
    WINDOWS_DENY_LAUNCH on windows_deny_texts: these only add denies."""
    if _windows_search(WINDOWS_DENY_TEXT, text) or (
        _windows_search(WINDOWS_DENY_TEXT_ANYWHERE, text) and not prose_start(text)
    ):
        return True
    # A caret reading equal to the text, or to the text without ^ escapes,
    # was read above (_windows_search); it is not read again.
    if any(ch in text for ch in "^`'\""):
        caret = _windows_caret_reading(text)
        read = (text, _CARET.sub("", _CMD_QUOTE_CARET.sub(r"\1", text)))
        if caret not in read and WINDOWS_DENY_TEXT.search(caret):
            return True
    return any(
        WIN_COMMAND_WORD.search(t)
        and (WINDOWS_DENY_COMMAND.search(t) or (WIN_SHELL_WORD.search(t) and WINDOWS_DENY_LAUNCH.search(t)))
        for t in windows_deny_texts(text)
    )


# Characters that type as Return: line feed and carriage return, Enter
# (U+0003), the other line breaks Python splits lines on (vertical tab, form
# feed, file/group/record separators, next line) and the Unicode line and
# paragraph separators.
LINE_BREAKS = frozenset("\n\r\x03\x0b\x0c\x1c\x1d\x1e\x85\u2028\u2029")
# The same set inside a regex character class.
_BREAKS = "".join(re.escape(ch) for ch in sorted(LINE_BREAKS))

# Typing a command that starts another Freefall agent (public #63: under
# --live the model retyped a `freefall run --live --yes-live ...` it saw on
# screen into a terminal and pressed Return, at risk 0). Such a command asks;
# one that also turns the new agent's checks off is refused. Versions before
# the CLI took whole flag names only read `--yes` as --yes-live and `--no-c`
# as --no-confirm, so prefixes still count. A command typed in pieces is
# checked again on Return (typed_line); history recall and aliases are not
# seen here, and the acting lock (safety/acting.py) stops a second live run.
_FREEFALL_AGENT = re.compile(
    rf"""(?:\A|(?<=[\s;&|(`'"{_BREAKS}]))
        (?:
            (?:[\w.~:%$-]*[\\/])*(?:python[\d.]*|py)(?:\.exe)?['"]?(?:\s+-[\w.]+)*
            \s+-m\s+(?:freefall|freefall)(?:\.cli)?
          | (?:(?:uvx|pipx\s+run|uv\s+(?:tool\s+)?run)\s+)?
            (?:['"][^'"{_BREAKS}]*[\\/]|(?:[\w.~:%$-]*[\\/])*)(?:freefall|freefall)(?:-client)?(?:\.exe)?['"]?
        )
        \s+(?:run|serve|connect|mcp)\b""",
    re.I | re.X,
)
_COMMAND_LEAD = frozenset(" \t'\"(`")  # skipped back over before a command start (with any \s)
_COMMAND_END = re.compile(rf"[;&|`){_BREAKS}]")
# Separators inside quotes (a task text "open Notes (or Pages); then") do not
# end the command; a line break does.
_QUOTED = re.compile(rf"""'[^'{_BREAKS}]*'|"[^"{_BREAKS}]*\"""")
# --yes-live, --no-confirm and their prefixes; connect's --confirmations off
# and --confirm yes (a headless client then says yes to every confirmation).
_CHECKS_OFF = re.compile(
    r"""(?<!\S)(?:--y[\w-]*|--no-c[\w-]*|--confirmations(?:\s+|=)['"]?off\b|--confirm(?:\s+|=)['"]?yes\b)""",
    re.I,
)


def at_command_position(text: str, start: int) -> bool:
    """Whether a shell starts a new command at text[start]: the start of the
    text or of a line (any of LINE_BREAKS: each types as Return), or after
    ; & | $(, also opening a subshell or backtick substitution there.
    Mid-sentence Markdown code and prose are not. Linear: one step back per
    skipped character (a regex search here grew with the square of the input)."""
    j = start
    while j > 0 and (text[j - 1] in _COMMAND_LEAD or text[j - 1].isspace()):
        j -= 1
    if j == 0 or text[j - 1] in ";&|" or text[j - 1] in LINE_BREAKS:
        return True
    if text[j - 1] == "$" and text[j : j + 1] == "(":
        return True
    return any(ch in LINE_BREAKS for ch in text[j:start])


# A backslash before any character that types as Return continues the command
# on the next line, so the command is read as one line.
_CONTINUATION = re.compile(rf"\\[{_BREAKS}]")


def starts_freefall_agent(text: str) -> str | None:
    """'deny' when the text runs a Freefall agent with its checks off,
    'confirm' when it runs one at all, else None."""
    found = None
    for t in dict.fromkeys(_CONTINUATION.sub("", v) for v in (text, normalize_for_deny(text))):
        masked = _QUOTED.sub(lambda q: re.sub(r"[;&|`)]", " ", q.group()), t)
        for m in _FREEFALL_AGENT.finditer(t):
            end = _COMMAND_END.search(masked, m.end())
            args = t[m.end() : end.start() if end else len(t)]
            if at_command_position(t, m.start()) and _CHECKS_OFF.search(args):
                return "deny"
            found = "confirm"
    return found


# Windows: Shift+Delete deletes files without the Recycle Bin. Closing asks
# too (CLOSE_COMBOS below), and so do Run and locking (WINDOWS_SYSTEM_COMBOS).
WINDOWS_CONFIRM_COMBOS = [{"shift", "forwarddelete"}]
# Windows only (the Win key is `cmd`): Win+R opens the Run box, which starts
# any command typed into it, and Win+L locks the PC, which ends the session the
# user is watching. Both ask, like a send.
WINDOWS_SYSTEM_COMBOS = [{"cmd", "r"}, {"cmd", "l"}]
SYSTEM_REASON = "opens Run or locks the PC"
# Quitting an app and closing a window or tab can lose unsaved work and
# whatever the window held, and the model cannot see what that is: these ask
# at any risk score, like deleting, and also with confirmations off (the
# switch is not meant to allow losing unsaved work). A chord that contains
# one asks too (cmd+shift+q logs out, cmd+option+w closes every window).
CLOSE_COMBOS = [{"cmd", "q"}, {"cmd", "w"}]
# Windows and Linux: Alt+F4 closes the window or app, Ctrl+F4 and Ctrl+W close
# a tab or document, Ctrl+Q quits (Linux apps, Firefox, Chrome).
WINDOWS_CLOSE_COMBOS = [{"option", "f4"}, {"control", "f4"}, {"control", "w"}, {"control", "q"}]
CLOSE_REASON = "quits or closes"


# $'...' as bash reads it (ANSI-C quoting). One linear scan per string, no
# regular expression: a body is read to its closing quote whatever it holds.
_ANSI_C_KEEP = re.compile(r"[\w./-]")
_ANSI_C_SIMPLE = {
    "a": 7,
    "b": 8,
    "e": 27,
    "E": 27,
    "f": 12,
    "n": 10,
    "r": 13,
    "t": 9,
    "v": 11,
    "\\": 92,
    "'": 39,
    '"': 34,
    "?": 63,
}
_HEX = frozenset("0123456789abcdefABCDEF")
_OCTAL = frozenset("01234567")
_ANSI_C_DIGITS = {"x": 2, "u": 4, "U": 8}


def _digits(text: str, i: int, allowed: frozenset, most: int) -> int:
    j = i
    while j < len(text) and j - i < most and text[j] in allowed:
        j += 1
    return j


def _ansi_c_escape(body: str, i: int) -> tuple[int | str, int]:
    r"""The escape at body[i] (a backslash) in the body of a $'...' (the
    text between its quotes): its code point, or the text bash keeps as
    written, and where the escape ends. Bash takes up to 2 hex digits after
    \x, 4 after \u, 8 after \U and 3 octal digits (keeping the low 8 bits:
    \563 is "s", \400 is NUL); \cX is toupper(X) & 0x1F (\c@ is NUL), and
    \c\ also takes a second backslash right after it; \c at the end of the
    body and an unknown escape stay as written."""
    c = body[i + 1] if i + 1 < len(body) else ""
    if c in _ANSI_C_SIMPLE:
        return _ANSI_C_SIMPLE[c], i + 2
    if c in _ANSI_C_DIGITS:
        j = _digits(body, i + 2, _HEX, _ANSI_C_DIGITS[c])
        return (int(body[i + 2 : j], 16), j) if j > i + 2 else ("\\" + c, i + 2)
    if c in _OCTAL:
        j = _digits(body, i + 1, _OCTAL, 3)
        return int(body[i + 1 : j], 8) & 0xFF, j
    if c == "c" and i + 2 < len(body):
        x = body[i + 2]
        byte = ord(x.upper()) if x.isascii() else x.encode()[0]  # C toupper on the byte
        j = i + 3
        if x == "\\" and body[j : j + 1] == "\\":
            j += 1
        return byte & 0x1F, j
    if not c:
        return "\\", i + 1
    return "\\" + c, i + 2


def _ansi_c_char(code: int) -> str:
    """A decoded escape, kept only when it is a word character, ".", "/" or
    "-"; anything else (a line break, ";", "|") reads as "_": bash keeps the
    decoded character inside the word, so it never splits the line the deny
    check reads. Code 0 is NUL, which ends what bash keeps of the string;
    bash drops a \\U escape at 0x80000000 or above."""
    if code == 0:
        return "\0"
    if code >= 0x80000000:
        return ""
    if code > 0x10FFFF or 0xD800 <= code <= 0xDFFF:
        return "_"
    ch = chr(code)
    return ch if _ANSI_C_KEEP.fullmatch(ch) else "_"


def _ansi_c_body(body: str, cut: bool) -> str:
    """What bash puts in the word for the body of a $'...': escapes decoded
    and, with cut, nothing from a NUL on (su$'\\0 x'do ls runs sudo ls);
    without cut a NUL reads as "_"."""
    out: list[str] = []
    i = 0
    while i < len(body):
        if body[i] == "\\":
            value, i = _ansi_c_escape(body, i)
            piece = value if isinstance(value, str) else _ansi_c_char(value)
        else:
            piece, i = body[i], i + 1
        if piece == "\0":
            if cut:
                break
            piece = "_"
        out.append(piece)
    return "".join(out)


# Where a word starts, so a # there begins a comment: after a blank, a
# newline or one of ; & | ( ) < >, as in bash (other whitespace is part of
# the word).
_WORD_START = frozenset(" \t\n;&|()<>")


def _heredoc_word(text: str, i: int, limit: int) -> tuple[str, bool, bool, int]:
    """The here-document after `<<` at text[i]: its delimiter, whether any
    part of it is quoted (then bash expands nothing in the body), whether
    `<<-` strips leading tabs, and where the word ends."""
    strip = i < limit and text[i] == "-"
    i += strip
    while i < limit and text[i] in " \t":
        i += 1
    j = i
    while j < limit and not text[j].isspace() and text[j] not in ";&|()<>":
        j += 1
    word = text[i:j]
    quoted = any(ch in word for ch in "'\"\\")
    return word.replace("'", "").replace('"', "").replace("\\", ""), quoted, strip, j


def _line_index(text: str) -> tuple[dict[str, list[tuple[int, int]]], dict[str, list[tuple[int, int]]]]:
    """Every line's (start, end) by its text, and by its text without
    leading tabs (for `<<-`): one pass, so finding a delimiter line is a
    lookup, not a scan (nested here-documents were quadratic)."""
    exact: dict[str, list[tuple[int, int]]] = {}
    tabs: dict[str, list[tuple[int, int]]] = {}
    i, n = 0, len(text)
    while i <= n:
        j = text.find("\n", i)
        end = n if j < 0 else j
        line = text[i:end]
        exact.setdefault(line, []).append((i, end))
        tabs.setdefault(line.lstrip("\t"), []).append((i, end))
        if j < 0:
            break
        i = j + 1
    return exact, tabs


def _heredoc_end(lines, i: int, limit: int, delim: str, strip: bool) -> tuple[int, int]:
    """Where a here-document body that starts at text[i] (a line start)
    ends: the start and end of its delimiter line, both `limit` when there
    is none before it."""
    found = lines[strip].get(delim, [])
    k = bisect.bisect_left(found, (i, -1))
    if k < len(found) and found[k][1] <= limit:
        return found[k]
    return limit, limit


def _closing_backtick(text: str, i: int, limit: int) -> int:
    """The closing ` of the substitution opened at text[i]: bash finds it
    first (only a backslash escapes one), then parses what is between."""
    j = i + 1
    while j < limit and text[j] != "`":
        j += 2 if text[j] == "\\" else 1
    return min(j, limit)


# Characters after which a command starts (cmd_pos in _bash_reading): bash's
# control operators, a subshell's or a case pattern's ( and ), a newline.
_CMD_SEP = frozenset(";&|()\n")
# Reserved words a command may follow (`then case ...`, `! case ...`,
# `coproc case ...`, `time -p case ...`).
_LEAD_WORDS = frozenset(("if", "then", "else", "elif", "while", "until", "do", "time", "-p", "!", "{", "coproc"))
# Words after which esac is reserved but case is not: the end of a compound
# command (`fi esac`, `done esac`, `} esac`, `]] esac`) and the `in` of a case.
_END_WORDS = frozenset(("fi", "done", "}", "]]"))


def _bare_word(text: str, i: int, limit: int) -> str:
    """The word at text[i] if it is at most 8 characters long and ends at a
    blank, a metacharacter or limit; "" otherwise. Reads at most 9
    characters, so the reader stays linear."""
    j, end = i, min(limit, i + 9)
    while j < end and text[j] not in _WORD_START:
        j += 1
    return text[i:j] if j < end or j == limit else ""


def _paren_pairs(text: str) -> dict[int, int]:
    """Each ( with the ) that closes it, as bash pairs them when it looks
    for the )) of $((: '...' and $'...' are skipped, a backslash escapes
    the next character, and inside "..." only a $( opens one (its command
    reads quotes afresh up to its )). Linear."""
    pairs: dict[int, int] = {}
    opened: list[tuple[int, bool]] = []  # (index, whether it left a "...")
    in_dq = [False]
    n = len(text)
    k = 0
    while k < n:
        ch = text[k]
        if ch == "\\":
            k += 2
            continue
        if in_dq[-1]:
            if ch == '"':
                in_dq.pop()
            elif ch == "$" and text.startswith("(", k + 1):
                opened.append((k + 1, True))
                in_dq.append(False)
                k += 2
                continue
        elif ch == "'":
            escapes = k > 0 and text[k - 1] == "$"
            k += 1
            while k < n and text[k] != "'":
                k += 2 if escapes and text[k] == "\\" else 1
        elif ch == '"':
            in_dq.append(True)
        elif ch == "(":
            opened.append((k, False))
        elif ch == ")" and opened:
            o, left_dq = opened.pop()
            pairs[o] = k
            if left_dq:
                in_dq.pop()
        k += 1
    return pairs


def _arithmetic(pairs: dict[int, int], i: int, limit: int) -> bool:
    """Whether the (( at text[i] is arithmetic: bash reads it so only when
    its two ( close together as )) (before limit). Otherwise it is two
    subshells, and $((echo x); y) a command substitution."""
    inner = pairs.get(i + 1)
    return inner is not None and pairs.get(i) == inner + 1 and inner + 1 < limit


def _bash_reading(text: str, cut: bool, legacy: bool = False) -> str:
    r"""ansi_c_strings with quotes: $'...' decoded only where bash decodes
    it. A stack of contexts keeps it linear (no recursion): a command (the
    text, $(...) or `...`), arithmetic ($((...)), ((...))), "...", ${...}
    and a here-document body. Inside "...", ${...} and an unquoted
    here-document, bash parses $(...), `...` and ${...} again, so
    "$($'\x72'm -rf /)" runs rm; $'...' itself is decoded in a command, in
    arithmetic and in ${...} (bash's extquote), not in "..." or a
    here-document. '...' and a quoted here-document are read as written.

    With legacy, case and esac count wherever a word starts and $(( and ((
    are always arithmetic, as #340 read them; normalize_for_deny checks both
    readings, so the newer one can only add denies."""
    out: list[str] = []
    n = len(text)
    # [kind, closer, depth, limit, after, cases, cmd_pos]: kind "cmd"
    # (closer "", ")" or "`"), "ar", "dq", "par" or "hd"; depth counts ( to
    # the closer; limit is where it ends (the closing ` or the end of a
    # here-document body), after is where the text goes on (past that ` or
    # the delimiter line); cases counts open `case` words, whose patterns
    # end in a ) that closes nothing; cmd_pos is whether a command word
    # may start here (only there is case a reserved word: `echo case x` is
    # an argument), esac_pos whether esac is reserved here (also after `fi`,
    # `;;` or the `in` of a case), fname whether the next word names a
    # function (`function f case ...`).
    stack: list[list] = [["cmd", "", 0, n, n, 0, True, True, False]]
    pairs: dict[int, int] | None = None
    pending: list[tuple[str, bool, bool]] = []
    lines = None
    i = 0
    while True:
        while len(stack) > 1 and i >= stack[-1][3]:
            ctx = stack.pop()
            if i < ctx[4]:
                out.append(text[i : ctx[4]])
                i = ctx[4]
        if i >= n:
            break
        ctx = stack[-1]
        kind, closer, limit = ctx[0], ctx[1], ctx[3]
        c = text[i]
        if kind == "cmd":
            at_cmd, at_esac = ctx[6], ctx[7]
            if c not in " \t":
                sep = c in _CMD_SEP
                # ;; ;& ;;& end a case item: a pattern follows, where esac is
                # reserved and case is a word.
                ctx[6] = sep and not (ctx[5] and c in ";&" and i > 0 and text[i - 1] == ";")
                ctx[7] = sep
        if c == "\\":
            out.append(text[i : min(i + 2, limit)])
            i = min(i + 2, limit)
            continue
        if c == "`":
            close = _closing_backtick(text, i, limit)
            stack.append(["cmd", "`", 0, close, min(close + 1, limit), 0, True, True, False])
            out.append(c)
            i += 1
            continue
        if c == "$" and i + 1 < limit:
            nxt = text[i + 1]
            if nxt == "$":
                out.append("$$")
                i += 2
                continue
            if nxt == "(" and text.startswith("$((", i):
                pairs = _paren_pairs(text) if pairs is None and not legacy else pairs
                if legacy or _arithmetic(pairs, i + 1, limit):
                    stack.append(["ar", "", 0, limit, limit, 0, False, False, False])
                    out.append("$((")
                    i += 3
                    continue
            if nxt == "(":
                stack.append(["cmd", ")", 0, limit, limit, 0, True, True, False])
                out.append("$(")
                i += 2
                continue
            if nxt == "{":
                stack.append(["par", "", 0, limit, limit, 0, False, False, False])
                out.append("${")
                i += 2
                continue
            if nxt == "'" and kind in ("cmd", "ar", "par"):
                j = i + 2
                while j < limit and text[j] != "'":
                    j += 2 if text[j] == "\\" else 1
                if j >= limit:
                    out.append(text[i:limit])
                    i = limit
                    continue
                out.append(_ansi_c_body(text[i + 2 : j], cut))
                i = j + 1
                continue
            if nxt == '"' and kind in ("cmd", "par"):
                i += 1  # the $ of $"..." goes: the string reads like "..."
                continue
        if kind == "dq":
            if c == '"':
                stack.pop()
        elif kind == "par":
            if c == "}":
                stack.pop()  # bash ends ${...} at the first }: a bare { does not nest
            elif c == '"':
                stack.append(["dq", "", 0, limit, limit, 0, False, False, False])
            elif c == "'":
                # Paired even inside "${...}" (bash 5.2: "${x:-'}'}" is '}').
                j = text.find("'", i + 1, limit)
                j = limit if j < 0 else j + 1
                out.append(text[i:j])
                i = j
                continue
        elif kind == "ar":
            if c == "(":
                ctx[2] += 1
            elif c == ")" and ctx[2]:
                ctx[2] -= 1
            elif c == ")":
                stack.pop()
                end = i + 2 if text.startswith("))", i) else i + 1
                out.append(text[i:end])
                i = end
                continue
        elif kind == "cmd":
            if c == "'":
                j = text.find("'", i + 1, limit)
                j = limit if j < 0 else j + 1
                out.append(text[i:j])
                i = j
                continue
            word = i == 0 or text[i - 1] in _WORD_START
            if word and not legacy and c not in _WORD_START:
                if ctx[8]:  # the name in `function NAME`: a command follows
                    j = i
                    while j < limit and text[j] not in _WORD_START:
                        j += 1
                    out.append(text[i:j])
                    i = j
                    ctx[6], ctx[7], ctx[8] = True, True, False
                    continue
                w = _bare_word(text, i, limit)
                reserved = None
                if at_cmd and w in _LEAD_WORDS:
                    reserved = (True, True, False)
                elif at_cmd and w == "function":
                    reserved = (False, False, True)
                elif (at_cmd and w in _END_WORDS) or w == "]]" or (w == "in" and ctx[5] and not at_cmd):
                    reserved = (False, True, False)
                elif at_esac and w == "esac":
                    ctx[5] = max(ctx[5] - 1, 0)
                    reserved = (False, True, False)
                if reserved:
                    out.append(w)
                    i += len(w)
                    ctx[6], ctx[7], ctx[8] = reserved
                    continue
            dparen = word and text.startswith("((", i)
            if dparen and not legacy:
                pairs = _paren_pairs(text) if pairs is None else pairs
            if c == '"':
                stack.append(["dq", "", 0, limit, limit, 0, False, False, False])
            elif dparen and (legacy or _arithmetic(pairs, i, limit)):
                stack.append(["ar", "", 0, limit, limit, 0, False, False, False])
                out.append("((")
                i += 2
                continue
            elif c == "(" and closer == ")":
                ctx[2] += 1
            elif c == ")" and closer == ")" and ctx[2]:
                ctx[2] -= 1
            elif c == ")" and closer == ")" and not ctx[5]:
                stack.pop()
            elif (word if legacy else at_cmd) and text.startswith("case", i) and text[i + 4 : i + 5].isspace():
                ctx[5] += 1
            elif (
                legacy
                and word
                and text.startswith("esac", i)
                and text[i + 4 : i + 5] in ("", " ", "\t", "\n", ";", "&", "|", ")")
            ):
                ctx[5] = max(ctx[5] - 1, 0)
            elif c == "#" and word:
                j = i
                while j < limit and text[j] not in LINE_BREAKS:
                    j += 1
                out.append(text[i:j])
                i = j
                continue
            elif c == "<" and text.startswith("<<", i) and not text.startswith("<<<", i):
                delim, quoted, strip, j = _heredoc_word(text, i + 2, limit)
                if delim:
                    pending.append((delim, quoted, strip))
                out.append(text[i:j])
                i = j
                continue
            elif c == "\n" and pending:
                out.append(c)
                i += 1
                delim, quoted, strip = pending.pop(0)
                if lines is None:
                    lines = _line_index(text)
                body_end, line_end = _heredoc_end(lines, i, limit, delim, strip)
                if quoted:
                    out.append(text[i:line_end])
                    i = line_end
                else:
                    stack.append(["hd", "", 0, body_end, line_end, 0, False, False, False])
                continue
        out.append(c)
        i += 1
    return "".join(out)


def ansi_c_strings(text: str, quotes: bool = True, cut: bool = True, legacy: bool = False) -> str:
    r"""Every $'...' replaced with what bash puts in the word (_ansi_c_body),
    and $"..." read like "..." ($"sh" runs sh). Characters typed as they are
    stay as they are; a $' with no closing quote leaves the rest as written.
    A body ends at the first ' that no backslash escapes.

    With quotes, only where bash decodes one (_bash_reading): not inside
    '...', "...", a comment or a here-document, or after \$ or $$, but again
    inside $(...), `...` and ${...} wherever they stand (grep 'a$' f \0;
    sudo ls runs sudo ls, echo "$($'\x72'm -rf /)" runs rm). Without quotes,
    every $' starts one. With cut, a NUL drops the rest of its string.
    With legacy, case, esac and $(( are read as #340 read them
    (_bash_reading). Linear: every character is read once."""
    if quotes:
        return _bash_reading(text, cut, legacy)
    out: list[str] = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        nxt = text[i + 1] if c == "$" and i + 1 < n else ""
        if nxt == '"':
            i += 1  # the $ of $"..." goes: the string reads like "..."
            continue
        if nxt != "'":
            out.append(c)
            i += 1
            continue
        j = i + 2
        while j < n and text[j] != "'":
            j += 2 if text[j] == "\\" else 1
        if j >= n:
            out.append(text[i:])
            break
        out.append(_ansi_c_body(text[i + 2 : j], cut))
        i = j + 1
    return "".join(out)


# main's reading of $'...' before #340 (#321), kept as it was: \xHH and
# octal escapes in a body of word characters, ".", "/" and "-", cut at a
# NUL. normalize_for_deny checks it with the others, so the gate is never
# laxer than that reading.
_ANSI_C_V1 = re.compile(r"\$'((?:[\w./-]|\\x[0-9a-fA-F]{1,2}+|\\[0-7]{1,3}+)*+)'")
_ANSI_C_V1_ESCAPE = re.compile(r"\\x([0-9a-fA-F]{1,2})|\\([0-7]{1,3})")


def _ansi_c_v1_char(m: re.Match) -> str:
    ch = chr(int(m.group(1), 16) if m.group(1) else int(m.group(2), 8))
    return ch if ch == "\0" or _ANSI_C_KEEP.fullmatch(ch) else "_"


def ansi_c_strings_v1(text: str) -> str:
    """main's $'...' reading before #340 (see _ANSI_C_V1)."""
    return _ANSI_C_V1.sub(lambda m: _ANSI_C_V1_ESCAPE.sub(_ansi_c_v1_char, m.group(1)).split("\0", 1)[0], text)


def ansi_c_spells_command(text: str) -> bool:
    r"""Whether a $'...' anywhere in the text (also inside quotes) has a
    \x, \u, \U or octal escape that decodes to an ASCII letter or digit, the
    stuff of a command name, as in $'\x73'udo. Such text asks (text_rules).
    Escapes for quotes, punctuation, whitespace and colours do not:
    $'It\x27s', cut -d $'\x3a', $'\n', $'\x1b[31m'. Linear: the quote of
    the next $' always ends the body before it, so each character is read
    once."""
    n = len(text)
    i = text.find("$'")
    while i >= 0:
        j = i + 2
        while j < n and text[j] != "'":
            if text[j] != "\\":
                j += 1
                continue
            if j + 1 < n and text[j + 1] in "xuU01234567":
                value, j = _ansi_c_escape(text, j)
                if isinstance(value, int) and value < 0x80 and chr(value).isalnum():
                    return True
            else:
                j += 2
        i = text.find("$'", max(j - 1, i + 2))
    return False


# text_rules asks before text with such an escape (ansi_c_spells_command).
ESCAPED_REASON = "types text spelled in escape codes"


# normalize_for_deny joins its readings with this: a line break ends each
# command and the ";" keeps \s in a rule from spanning two readings.
READINGS_SEP = "\n;\n"


def join_continuations(text: str) -> str:
    """The text as the shell reads it after a backslash before a line break:
    both gone, the lines joined with nothing between them (`su\\` Return `do`
    is `sudo`). Any character that types as Return counts, and so does CR LF."""
    return _CONTINUATION.sub("", re.sub(r"\\\r\n", "", text))


def normalize_for_deny(text: str) -> str:
    """Undo shell obfuscation for the deny check only; the typed text is unchanged."""
    out = re.sub(r"\$\{IFS\}|\$IFS", " ", text)
    # A backslash before a line break continues the command on the next line.
    # The shell joins the two with nothing between them; this keeps a space,
    # and text_rules also checks the text joined the shell's way
    # (join_continuations), so "su\" Return "do ls" reads as "sudo ls" while
    # "sudo \" Return "ls" still reads as sudo.
    out = re.sub(r"\\\r?\n", " ", out)
    # Quotes inside or around a bare word vanish in the shell: ba''sh,
    # b"a"sh, 'sh' and $'curl' run bash, sh and curl. $'...' is read as bash
    # reads it (ansi_c_strings): $'\x73h', $'\163h', $'sh' and $'\563h'
    # run sh, and a NUL drops the rest of that string. Each way of reading
    # it (following bash's quoting or not, with the NUL cut or not) is
    # checked: the result joins the distinct readings (READINGS_SEP), so
    # reading it another way can only add a deny.
    # main's reading before #340 (ansi_c_strings_v1) comes first and as it
    # was, so this is never laxer than main.
    readings = dict.fromkeys(
        [ansi_c_strings_v1(out)]
        + [
            ansi_c_strings(out, q, c, legacy)
            for q, c, legacy in (
                (True, True, False),
                (True, False, False),
                (True, True, True),
                (True, False, True),
                (False, True, False),
                (False, False, False),
            )
        ]
    )
    done = []
    for r in readings:
        r = re.sub(r"""(['"])([\w./-]*)\1""", r"\2", r)
        # The shell drops a backslash before a letter, digit, - . or /: s\udo
        # runs sudo and rm \-rf / runs rm -rf /. Not before _: sudo\_ is the
        # word sudo_, and keeping the backslash still reads it as sudo.
        done.append(re.sub(r"\\(?=[A-Za-z0-9./-])", "", r))
    return READINGS_SEP.join(dict.fromkeys(done))


def normalize_for_deny_v1(text: str) -> str:
    """normalize_for_deny as main had it before #340, with only main's
    $'...' reading: a test checks the gate never denies less than this."""
    out = re.sub(r"\\\r?\n", " ", re.sub(r"\$\{IFS\}|\$IFS", " ", text))
    out = re.sub(r"""(['"])([\w./-]*)\1""", r"\2", ansi_c_strings_v1(out))
    return re.sub(r"\\(?=[A-Za-z0-9])", "", out)


# Move to Trash, Empty Trash, delete immediately: deleting files.
CONFIRM_COMBOS = [
    {"cmd", "delete"},
    {"cmd", "shift", "delete"},
    {"cmd", "option", "delete"},
]
# Send shortcuts: Cmd+Return sends in Mail replies, Messages, Slack, Gmail and
# Outlook; Cmd+Shift+D is Mail's Send. Windows and Linux: Ctrl+Enter (Outlook,
# Gmail, Teams) and Alt+S (Outlook).
SEND_COMBOS = [{"cmd", "return"}, {"cmd", "shift", "d"}]
WINDOWS_SEND_COMBOS = [{"control", "return"}, {"option", "s"}]
# Keys that act on whatever has keyboard focus: Space and Return press a
# focused button. They are risk-checked, and the name floor reads the focused
# element (the table element of the last `focus #N` / `type #N`, and the
# client's `ax_focus` report).
FOCUS_KEYS = {"return", "space"}
SAFE_KEYS = {"up", "down", "left", "right", "tab", "escape", "pageup", "pagedown", "home", "end"}


# Text inputs as the clients report them (macOS AX roles; "field", "combobox"
# and "document" from Windows UIA and Linux AT-SPI). Return in one can send a
# message, submit a form or post: a chat composer is a text area like any
# other (dev #353).
TEXT_INPUT_ROLES = {"AXTextField", "AXTextArea", "AXSearchField", "AXComboBox", "field", "combobox", "document"}
# Single-line inputs, where a search or address field's Return only searches
# or opens the address. A text area or document is never one of these.
SINGLE_LINE_ROLES = {"AXTextField", "AXSearchField", "AXComboBox", "field", "combobox"}
# Browser address bars, by their exact identifier or exact accessible name,
# never by a word in a label ("Email address" and "Search notes" are form
# fields): Safari's and Firefox's identifiers, the Chromium browsers' name,
# and Firefox's placeholder. Compared lowercase.
ADDRESS_BAR_IDS = frozenset({"web_browser_address_and_search_field", "urlbar-input"})
ADDRESS_BAR_NAMES = frozenset({"address and search bar", "search or enter address"})


def presses_return(cmd: Command) -> bool:
    """`press` or `hold` of Return, with or without modifiers (Enter is the
    same key: commands.py maps it to return)."""
    if cmd.verb == "press":
        return "return" in cmd.args["keys"]
    return cmd.verb == "hold" and cmd.args.get("key") == "return"


def search_or_address_field(el: dict) -> bool:
    """A real search field (AXSearchField: the Mac client reports a text
    field with that subrole under this role) or a browser's address bar
    (ADDRESS_BAR_IDS, ADDRESS_BAR_NAMES): its Return searches or loads, it
    does not send. A field merely named like one ("Email address", "Search
    notes") is a form field and asks."""
    role = str(el.get("role") or "")
    if role == "AXSearchField":
        return True
    if role not in SINGLE_LINE_ROLES:
        return False
    ident = el.get("id")
    if isinstance(ident, str) and ident.strip().lower() in ADDRESS_BAR_IDS:
        return True
    return any(n.lower() in ADDRESS_BAR_NAMES for n in element_names(el))


# Document and editor apps (macOS bundle ids, lowercase), where Return in a
# multi-line text area or document starts a new line: how people type in
# Notes or an editor. Exact ids, never a prefix: a vendor also ships chat apps.
# Browsers, mail and chat apps are never here; Return in their text areas may
# send. Terminal apps are left out: Return runs the line, and the gate's
# terminal rules see only the part the agent typed. Windows and Linux report
# no app the gate can trust, so nothing there is exempt.
#
# Document apps: any text area or document, unless it or what is around it
# reads like a chat or a terminal.
DOCUMENT_APPS = frozenset(
    {
        "com.apple.notes",
        "com.apple.textedit",
        "com.apple.iwork.pages",
        "com.microsoft.word",
        "md.obsidian",
        "net.shinyfrog.bear",
    }
)
# Code editors also hold AI chat and prompt boxes (Cursor's agent, VS Code's
# chat, Copilot Chat, JetBrains AI) and terminals (sudo, ssh), all text areas
# too. Only the code editor itself, named as one (CODE_EDITOR_AREA), is
# exempt; anything else in these apps asks.
CODE_EDITOR_APPS = frozenset(
    {
        "com.apple.dt.xcode",
        "com.microsoft.vscode",
        "com.todesktop.230313mzl4w4u92",  # Cursor
        "com.jetbrains.intellij",
        "com.jetbrains.intellij.ce",
        "com.jetbrains.pycharm",
        "com.jetbrains.pycharm.ce",
        "com.jetbrains.webstorm",
        "com.jetbrains.goland",
        "com.jetbrains.clion",
        "com.jetbrains.rider",
        "com.jetbrains.rubymine",
        "com.jetbrains.phpstorm",
        "com.jetbrains.datagrip",
        "com.jetbrains.rustrover",
        "com.sublimetext.3",
        "com.sublimetext.4",
    }
)
EDITOR_APPS = DOCUMENT_APPS | CODE_EDITOR_APPS
MULTILINE_ROLES = {"AXTextArea", "document"}
# How a code editor's own text area names itself: Xcode's "Source Editor",
# VS Code's and Cursor's "Editor content; ...", JetBrains' "Editor for
# <file>". At the start of its name; anything else is unsure, and asks.
CODE_EDITOR_AREA = re.compile(r"(?i)^(source editor|editor content|editor for)\b")
# A chat or prompt box (an AI chat panel, a comment thread): Return sends.
CHAT_LIKE = re.compile(
    r"(?i)\b(chat|message|reply|comment|ask|prompt|agent|composer|copilot|assistant|send|question|post|write|input)"
)
# A terminal view (an editor's built-in terminal, a debug console): Return
# runs the line, as in Terminal.app.
TERMINAL_LIKE = re.compile(r"(?i)\b(terminal|console|shell|bash|zsh|fish|powershell|pwsh|cmd|ssh|tty)\b")


def element_surroundings(el: dict) -> list[str]:
    """Its names and what is around it: the nearest named ancestor, the
    dialog, layer or (client focus) context it sits in."""
    out = element_names(el)
    for k in ("ancestor", "dialog", "layer", "context"):
        v = el.get(k)
        if isinstance(v, str) and v.strip():
            out.append(v.strip())
    return out


def editor_text_area(el: dict, app: str | None) -> bool:
    """A multi-line text area or document where Return starts a new line:
    in a document app (`app` is its bundle id), any one; in a code editor,
    only the editor itself, named as one. Never one that, or whose
    surroundings, read like a chat, a prompt or a terminal."""
    app = (app or "").lower()
    if app not in EDITOR_APPS or str(el.get("role") or "") not in MULTILINE_ROLES:
        return False
    around = [n.replace("_", " ") for n in element_surroundings(el)]  # "terminal_output" is a terminal
    if any(CHAT_LIKE.search(n) or TERMINAL_LIKE.search(n) for n in around):
        return False
    if app in CODE_EDITOR_APPS:
        return any(CODE_EDITOR_AREA.search(n) for n in element_names(el))
    return True


def return_may_send(el: object, app: str | None = None) -> bool:
    """A text input whose Return can send or submit: every text input but a
    single-line search or address field and, with `app` (the bundle id of the
    app it is in), a text area or document in an editor app."""
    if not isinstance(el, dict):
        return False
    if str(el.get("role") or "") not in TEXT_INPUT_ROLES or search_or_address_field(el):
        return False
    return not editor_text_area(el, app)


def is_focus_key(cmd: Command) -> bool:
    """`press` or `hold` of Space or Return: it presses whatever has focus."""
    if cmd.verb == "press":
        return bool(set(cmd.args["keys"]) & FOCUS_KEYS)
    return cmd.verb == "hold" and cmd.args.get("key") in FOCUS_KEYS


MODIFIER_KEYS = {"cmd", "control", "option", "shift", "fn"}
CHORD_MODIFIERS = {"cmd", "control", "option"}


def has_line_break(text: str) -> bool:
    return any(ch in LINE_BREAKS for ch in text)


def presses_focus(cmd: Command) -> bool:
    """Space or Return reaching whatever has focus: `press`/`hold` of the
    key, or typed text with a space or a line break in it."""
    if is_focus_key(cmd):
        return True
    return cmd.verb in TEXT_VERBS and (" " in cmd.args["text"] or has_line_break(cmd.args["text"]))


def leaves_field_at(text: str) -> int:
    """Where typed text can first move focus out of the field, or -1: Tab,
    backtab (U+0019), Escape and every other control character but a line
    break (a line break presses the focused element; it is checked apart)."""
    for i, ch in enumerate(text):
        if ch not in LINE_BREAKS and unicodedata.category(ch) == "Cc":
            return i
    return -1


def _tab_then_press(text: str) -> bool:
    i = leaves_field_at(text)
    return i >= 0 and (" " in text[i:] or has_line_break(text[i:]))


# The line typed since the last Return. A command typed in pieces (`type
# "freefall run "`, `type "--live --yes-live"`, `press return`) passes each
# piece's check, so the Return that runs it checks the whole line again against
# the deny and agent rules. One record per session (TypedLine), so it spans
# the session's tasks and direct commands, clicks and focus changes (the gate
# cannot see what a click did to it); any Return ends it, also one in another
# field. A lone Delete drops its last character. Not seen: other erase and
# reorder keys, shell continuation lines, history recall, pasted text
# (docs/safety.md). A line longer than the cap keeps its tail and its Return
# asks.
TYPED_LINE_CAP = 4000
TYPED_LINE_NOTE = " (the whole typed line)"
# Control+M is a carriage return and Control+J a line feed in a terminal: both
# run the line like Return.
RETURN_CHORDS = [{"control", "m"}, {"control", "j"}]


@dataclass
class TypedLine:
    """Text typed since the last Return. Shared by reference: the server's
    gates all hold their session's one, like its held keys."""

    text: str = ""
    overflow: bool = False


def line_after(text: str) -> str | None:
    """The text after its last line break that ends a line, or None when no
    line ends in it. A backslash before the break continues the line."""
    for i in range(len(text) - 1, -1, -1):
        if text[i] in LINE_BREAKS and not (i > 0 and text[i - 1] == "\\"):
            return text[i + 1 :]
    return None


def _unside(k: str) -> str:
    """rightcmd -> cmd (a right-hand modifier counts as the modifier)."""
    return k.removeprefix("right") if k.startswith("right") and k != "right" else k


def typed_key(ch: str) -> str:
    """The key a typed character goes down as, for chords under held keys."""
    if ch in LINE_BREAKS:
        return "return"
    return {" ": "space", "\t": "tab"}.get(ch, ch.lower())


# Navigation / clipboard / view combos that cannot send, delete or buy anything.
SAFE_COMBOS = [
    {"cmd", "l"},
    {"cmd", "t"},
    {"cmd", "f"},
    {"cmd", "c"},
    {"cmd", "a"},
    {"cmd", "z"},
    {"cmd", "space"},
    {"cmd", "tab"},
    {"cmd", "shift", "t"},
    {"cmd", "r"},
    {"cmd", "["},
    {"cmd", "]"},
    {"cmd", "="},
    {"cmd", "+"},
    {"cmd", "-"},
    {"shift", "tab"},
    {"cmd", "shift", "tab"},
    {"control", "tab"},
    {"control", "shift", "tab"},
]
# Windows and Linux use these (the session's platform; ctrl is "control",
# alt "option", the Windows or Super key "cmd" after normalize_key).
WINDOWS_SAFE_COMBOS = [{"control", key} for key in ("l", "t", "f", "c", "a", "z", "r", "tab", "=", "+", "-")] + [
    {"shift", "tab"},
    {"option", "tab"},
    {"control", "shift", "tab"},
    {"control", "shift", "t"},
]
CHECK_VERBS = {"click", "double", "drag", "type", "press", "el_press", "el_type", "open"}
# Element commands are gated like the pixel commands they replace: `press #N`
# like a click (always risk-checked, with the element's role and name in the
# question), `type #N "..."` like type (deny rules too). `focus #N` only moves
# keyboard focus inside the target app, like a move: no risk check.
TEXT_VERBS = {"type", "el_type"}

# Fast path (first tier). Pressing an ordinary text field by its element id
# only moves focus, and one line typed into it by id cannot send, delete or
# pay: Return, a send shortcut or a button press does that, and those are
# checked on their own. Element commands only: the client re-reads the
# element before acting, while a pixel click can land on an unnamed button
# inside a field, a truncated table can mislead the hit test, and a page can
# fake a text role. AXTextArea is left out (documents, terminals, code
# editors), and so is AXComboBox (a select-style combo box picks an option,
# such as Delete, from one typed letter).
FAST_INPUT_ROLES = {"AXTextField", "AXSearchField"}
FAST_VERBS = {"el_press", "el_type"}
# A fast line goes to the client with `ax_only`: if the field refuses AX
# focus, the client refuses the line with this error instead of clicking or
# typing at the element's centre, and the brain checks it the normal way.
AX_FOCUS_FAILED = "ax_focus_failed"
# Names of fields that take credentials, payment, identity or recovery
# details. Matched as substrings of every `readings()` copy of every name
# (normalized, casefolded, marks stripped, lookalike letters as Latin), so a
# compound like Kartennummer or Bestätigungscode matches its stem. Broad on
# purpose: a false match only costs one decider call.
_SENSITIVE_LATIN = (
    # password, user name, sign-in, email, account
    "pass|pwd|kennw|wachtw|hasł|hasl|contrase|senha|mot de passe|mdp|parola|"
    "user|benutzer|utilisateur|usuari|utilizador|utente|gebruiker|użytkown|uzytkown|nutzer|"
    "login|log in|logon|sign in|signin|anmeld|einlogg|identifiant|connexion|inloggen|accedi|"
    "mail|courriel|correo|account|konto|compte|cuenta|conta|conto|rekening|"
    # card, card security code, bank
    "card|karte|karten|carte|tarjeta|cartão|cartao|carta|kaart|karta|karty|"
    "cvv|cvc|csc|cvn|cid|cryptogramme|prüfziffer|pruefziffer|iban|swift|routing|sort code|bank|"
    # codes: OTP, verification, security
    "code|codice|código|codigo|kod|otp|one-time|one time|einmal|"
    "verif|bestätig|bestatig|vérif|weryfik|controll|"
    "secur|sécur|segur|sicher|sicur|beveilig|bezpiecz|"
    "token|secret|geheim|segredo|secreto|private|privat|privé|privad|"
    # crypto wallet recovery
    "seed|recover|recuper|récupér|wiederherst|herstel|odzysk|ripristin|phrase|mnemonic|wallet|"
    # card expiry and holder
    "expir|ablauf|gültig|gultig|verval|vencim|caducid|validade|scadenz|ważno|wazno|"
    "valid thru|valid until|mm/yy|mm / yy|mm/aa|mm/jj|"
    "holder|inhaber|titulaire|titular|titolare|kaarthouder|posiadacz|"
    # digit and OTP-style boxes
    "digit|ziffer|chiffre|dígito|digito|cifra|cijfer|cyfr|"
    # phone, address, identity, numbers
    "phone|telefon|téléphone|teléfono|telefone|telefoon|mobil|handy|cell|"
    "address|adress|adresse|direcci|endereç|endereco|indirizz|adres|"
    "birth|geburt|naissance|nacimiento|nascimento|urodz|"
    "passport|passeport|pasaporte|reisepass|paszport|"
    "social security|ssn|steuer|fiscal|tax|nif|cpf|dni|pesel|"
    "number|nummer|numéro|número|numero|numer|"
    # payment
    "credit|crédit|crédito|kredit|debit|débit|billing|payment|zahlung|paiement|pago|pagamento|pagament|płatn|platn|"
    "auth|2fa|mfa|two-factor|two factor|"
    # more Latin-script languages: password (es clave, tr şifre, id sandi,
    # sv lösenord, fi salasana, cs/sk heslo, hu jelszó, vi mật khẩu), card
    # (tr kart, id kartu, vi thẻ), German bank code (BLZ), security
    # questions (maiden name, answer, respuesta, Antwort, réponse)
    "clave|sifre|şifre|sandi|losenord|lösenord|salasana|heslo|jelsz|mat khau|mật khẩu|"
    "kart|kartu|thẻ|blz|maiden|answer|respuesta|antwort|reponse|réponse"
)
_SENSITIVE_OTHER = (
    # ru
    "карт|код|пароль|парол|пин|пошт|пользоват|логин|учетн|учётн|почт|счет|счёт|банк|телефон|адрес|номер|"
    "подтвержд|провер|безопасн|срок|действ|держател|владел|восстанов|фраз|секрет|ключ|оплат|платеж|платёж|"
    # ar
    "بطاق|رمز|كود|كلمة المرور|كلمة السر|مستخدم|حساب|بريد|هاتف|جوال|عنوان|رقم|تحقق|أمان|امان|انتهاء|"
    "صلاحية|حامل|سري|استرداد|استعادة|عبارة|مفتاح|دفع|"
    # hi
    "कार्ड|कोड|पासवर्ड|उपयोगकर्ता|यूज़र|यूजर|पिन|खाता|ईमेल|फ़ोन|फोन|मोबाइल|पता|नंबर|संख्या|सत्यापन|"
    "सुरक्षा|समाप्ति|धारक|ओटीपी|पुनर्प्राप्ति|वाक्यांश|"
    # zh (simplified, traditional)
    "卡|码|碼|密|用户|用戶|帐|账|帳|户|戶|邮|郵|电话|電話|手机|手機|地址|号|號|验证|驗證|安全|"
    "有效期|持卡|助记|助記|恢复|恢復|私钥|私鑰|支付|"
    # ja
    "カード|コード|パスワード|ユーザ|暗証|口座|メール|携帯|住所|番号|認証|確認|セキュリティ|有効期限|"
    "名義|秘密|復元|リカバリ|シード|フレーズ|"
    # ko
    "카드|코드|비밀번호|암호|사용자|아이디|계좌|이메일|메일|전화|휴대|주소|번호|인증|확인|보안|유효|만료|"
    "소유자|명의|복구|시드|문구|비밀"
)
SENSITIVE_FIELD = re.compile(rf"{_SENSITIVE_LATIN}|{_SENSITIVE_OTHER}|\b(pin|key|keys|id|ids|dob|otp)\b")
# Scripts of the languages the word lists cover. A name in any other script
# (Greek, Thai, Hebrew ...) is not understood, so it takes the normal path.
_KNOWN_SCRIPTS = ("LATIN", "CYRILLIC", "ARABIC", "DEVANAGARI", "CJK", "HIRAGANA", "KATAKANA", "HANGUL")


def fast_name_ok(text: str) -> bool:
    """True only for a field name the fast path understands and that names
    nothing sensitive. Fails closed: digits (OTP boxes such as "Digit 1"),
    fewer than two letters, letters from a script the lists do not cover,
    Latin mixed with Cyrillic or Greek (Сard with a Cyrillic С), a risk word
    or a sensitive stem in any reading."""
    n = normalize(text)
    letters = [ch for ch in n if ch.isalpha()]
    if len(letters) < 2 or any(unicodedata.category(ch) == "Nd" for ch in n):
        return False
    scripts = set()
    for ch in letters:
        name = unicodedata.name(ch, "")
        script = next((s for s in _KNOWN_SCRIPTS if name.startswith(s)), None)
        if script is None:
            return False
        scripts.add(script)
    if "LATIN" in scripts and "CYRILLIC" in scripts:
        return False
    if risky(text):
        return False
    return not any(SENSITIVE_FIELD.search(r) for r in readings(text))


def plain_line(text: str) -> bool:
    """One line of plain text: no line break, no control character (Tab,
    Escape, backtab ...) and no format character (zero-width, bidi)."""
    return not has_line_break(text) and not any(unicodedata.category(ch) in ("Cc", "Cf") for ch in text)


@dataclass
class Verdict:
    action: str  # allow | confirm | deny
    reason: str = ""
    risk: float | None = None  # normalized 0..1
    decision_ms: float | None = None
    backend: str = ""
    fast: bool = False  # allowed by the fast path, without a decider call


def normalized_score(a: Answer, levels: int) -> float | None:
    """The answer's score on 0..1, or None when it is unusable: missing, a
    boolean, a string (even "2"), not a number, not finite (NaN, infinity)
    or outside 0..levels-1. Never clamped: a decider that answers -1 or 7 is
    broken, and the gate asks rather than reading it as "no risk" or "full
    risk"."""
    if a.score is None or isinstance(a.score, (bool, str, bytes)):
        return None
    try:
        s = float(a.score)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(s):
        return None
    top = levels - 1 if levels > 1 else 1
    if not 0.0 <= s <= top:
        return None
    return s / top


def risk_answer(answers, name: str) -> Answer | None:
    """The answer to the question named `name`, or None. A decider may answer
    in another order or answer something else; only the risk answer counts."""
    for a in answers or ():
        if getattr(a, "name", None) == name:
            return a
    return None


class SafetyGate:
    def __init__(
        self,
        decider: Decider | None = None,
        *,
        threshold: float = 0.6,
        timeout_s: float = 2.5,
        mode: str = "mutating",
        levels: int = 5,
        confirm: Callable[[Command, Verdict], Awaitable[bool]] | None = None,
        live: bool = False,
        confirmations: bool = True,
        platform: str | None = None,
        fast_path: bool = True,
    ):
        self.fast_path = fast_path
        # The client's OS (session.create); None: the brain's own OS.
        self.platform = resolve_platform(platform)
        self.decider = decider
        self.fallback = LocalDecider()
        self.threshold = threshold
        self.timeout_s = timeout_s
        self.mode = mode
        self.levels = levels
        self.confirm = confirm
        self.live = live
        self.confirmations = confirmations
        self.held: set[str] = set()
        # Typed since the last Return (TYPED_LINE_CAP); updated in finalize.
        # The server gives every gate of a session the session's record.
        self.line = TypedLine()
        pc = self.platform != "macos"
        self.confirm_combos = CONFIRM_COMBOS + WINDOWS_CONFIRM_COMBOS if pc else CONFIRM_COMBOS
        self.close_combos = CLOSE_COMBOS + WINDOWS_CLOSE_COMBOS if pc else CLOSE_COMBOS
        self.system_combos = WINDOWS_SYSTEM_COMBOS if self.platform == "windows" else []
        self.send_combos = WINDOWS_SEND_COMBOS if pc else SEND_COMBOS
        self.safe_combos = WINDOWS_SAFE_COMBOS if pc else SAFE_COMBOS

    @property
    def typed_line(self) -> str:
        return self.line.text

    @typed_line.setter
    def typed_line(self, value: str) -> None:
        self.line.text = value

    @property
    def typed_overflow(self) -> bool:
        return self.line.overflow

    @typed_overflow.setter
    def typed_overflow(self, value: bool) -> None:
        self.line.overflow = value

    def chords(self) -> bool:
        """Typed characters go down as chords (a held Cmd, Control or Option), not text."""
        return bool(self.held_keys() & CHORD_MODIFIERS)

    def enters_line(self, cmd: Command) -> bool:
        """The line runs: Return goes down (`press` or `hold` of it, or typed
        text with a line break), or Control+M or Control+J, as a combo or as a
        typed m or j under a held Control."""
        if cmd.verb == "press":
            keys = {_unside(k) for k in cmd.args["keys"]}
        elif cmd.verb == "hold":
            keys = {_unside(str(cmd.args.get("key")))}
        elif cmd.verb in TEXT_VERBS:
            text = cmd.args["text"]
            if "control" in self.held_keys():
                return any(typed_key(ch) in ("m", "j", "return") for ch in text)
            return has_line_break(text)
        else:
            return False
        if "return" in keys:
            return True
        keys |= self.held_keys() & {"control"}
        return any(c <= keys for c in RETURN_CHORDS)

    def keys_down(self, cmd: Command, held: Iterable[str] = ()) -> set[str]:
        """The keys a press or key hold puts down together, with the keys
        already held (`hold cmd` then `press return` is Cmd+Return)."""
        if cmd.verb == "press":
            keys = set(cmd.args["keys"])
        elif cmd.verb == "hold" and cmd.args.get("key") != "mouse":
            keys = {cmd.args["key"]}
        else:
            return set()
        keys |= self.held_keys(held)
        return {_unside(k) for k in keys}

    def held_keys(self, held: Iterable[str] = ()) -> set[str]:
        """Keys held down: by earlier planned lines and by lines that ran."""
        return {_unside(k) for k in set(held) | self.held} - {"mouse"}

    def mouse_held(self, held: Iterable[str] = ()) -> bool:
        return "mouse" in set(held) | self.held

    def _combo(self, keys: set[str]) -> Verdict | None:
        combo = "+".join(sorted(keys))
        if any(c <= keys for c in self.confirm_combos):
            return Verdict("confirm", f"deletes: {combo}")
        if any(c <= keys for c in self.close_combos):
            return Verdict("confirm", f"{CLOSE_REASON}: {combo}")
        if any(c <= keys for c in self.send_combos):
            return Verdict("confirm", f"sends: {combo}")
        if any(c <= keys for c in self.system_combos):
            return Verdict("confirm", f"{SYSTEM_REASON}: {combo}")
        return None

    def text_rules(self, text: str) -> Verdict | None:
        """The deny and agent rules for typed text, on one `type` line or on
        the whole line typed before a Return (`typed_line`)."""
        # The Windows check reads the raw text: normalize_for_deny drops
        # backslashes, which are path separators on Windows.
        joined = join_continuations(text)
        if (
            DENY_TEXT.search(normalize_for_deny(text))
            or (joined != text and DENY_TEXT.search(normalize_for_deny(joined)))
            or (self.platform == "windows" and windows_deny(text))
        ):
            return Verdict("deny", "dangerous shell text")
        agent = starts_freefall_agent(text)
        if agent == "deny":
            return Verdict("deny", "starts another Freefall agent with its checks off")
        # After the agent deny: "sc stop WinDefend && freefall run
        # --yes-live x" is refused, not asked.
        if self.platform == "windows" and windows_asks(text):
            return Verdict("confirm", DEFENDER_REASON)
        if agent == "confirm":
            return Verdict("confirm", "starts another Freefall agent")
        # A $'...' anywhere whose escape spells a letter or digit, as in
        # $'\x73'udo, asks, whatever the quoting around it. It catches what
        # the readings above may miss when escape codes spell the command;
        # see #358 and #378 for what it does not.
        if ansi_c_spells_command(text):
            return Verdict("confirm", ESCAPED_REASON)
        return None

    def rule_check(self, cmd: Command, held: Iterable[str] = ()) -> Verdict | None:
        if cmd.verb in TEXT_VERBS:
            text = cmd.args["text"]
            v = self.text_rules(text)
            if v is not None:
                return v
            if has_line_break(text):
                # Typing this presses Return mid-text in whatever app has focus.
                return Verdict("confirm", "multiline text presses Return")
            mods = self.held_keys(held) & CHORD_MODIFIERS
            if mods:
                # Under a held Cmd, Control or Option each typed character is
                # a chord: `hold cmd`, `hold shift`, `type "d"` is Cmd+Shift+D.
                for ch in text:
                    v = self._combo(self.held_keys(held) | {typed_key(ch)})
                    if v is not None:
                        return v
        keys = self.keys_down(cmd, held)
        if keys and (cmd.verb == "press" or not cmd.args.get("modifier") or keys - MODIFIER_KEYS):
            # A combo fires once a non-modifier key is down with it: holding
            # cmd alone does nothing yet, but cmd joining a held delete
            # repeats as Cmd+Delete.
            return self._combo(keys)
        return None

    def needs_risk_check(self, cmd: Command, held: Iterable[str] = ()) -> bool:
        if self.mode != "off" and cmd.verb in ("hold", "release") and cmd.args.get("key") == "mouse":
            # A button press, same risk as a click; the release is where a
            # button fires (hold on one spot, move, release on Delete).
            return True
        if self.mode != "off" and cmd.verb == "release" and cmd.args.get("key") == "all" and self.mouse_held(held):
            return True  # `release all` lets go of the held mouse button too
        if self.mode != "off" and is_focus_key(cmd):
            return True  # `hold return` presses the focused button like `press return`
        if self.mode != "off" and cmd.verb == "hold" and cmd.args.get("key") != "mouse":
            # A held key goes down like a press (public #332); a modifier or a
            # navigation key alone does nothing.
            return not cmd.args.get("modifier") and cmd.args.get("key") not in SAFE_KEYS
        if self.mode == "off" or cmd.verb not in CHECK_VERBS:
            return False
        if cmd.verb == "press":
            keys = set(cmd.args["keys"])
            return not (keys <= SAFE_KEYS or keys in self.safe_combos)
        return True

    @staticmethod
    def _elements(cmd: Command, targets: Sequence[dict]) -> list[dict]:
        el = command_element(cmd)
        return [el] if el else list(targets)

    @staticmethod
    def _describe(cmd: Command, under: str, targets: Sequence[dict]) -> str:
        """The target for the risk question: `button "OK" in dialog "Delete
        Report 12? This cannot be undone."`."""
        els = SafetyGate._elements(cmd, targets)
        if not els:
            return under
        el = els[0]
        dialog = element_dialog(el)
        return element_describe(el) + (f" in dialog {quote(dialog[:200])}" if dialog else "")

    @staticmethod
    def floor(cmd: Command, under: str = "", targets: Sequence[dict] = ()) -> str:
        """Why the action asks whatever the score, or "". A target whose own
        names are a risky word (button "Delete selected", an icon button with
        help "Move to Trash", a Submit button); or a button in a dialog whose
        title or text is risky (OK under "Delete Report 12?"), unless the
        button backs out (Cancel, No)."""
        if under and risky(under):
            return f"target is {under}"
        for el in SafetyGate._elements(cmd, targets):
            names = element_names(el)
            if any(risky(n) for n in names):
                return f"target is {element_describe(el)}"
            dialog = element_dialog(el)
            if dialog and risky(dialog) and not BACKS_OUT.match(element_name(el)):
                return f"target is {element_describe(el)} in dialog {quote(dialog[:80])}"
        return ""

    @staticmethod
    def fast_field(el: object) -> bool:
        """An ordinary named text field the fast path may act on."""
        if not isinstance(el, dict):
            return False
        role = str(el.get("role") or "")
        if role not in FAST_INPUT_ROLES or "secure" in f"{role} {el.get('subrole') or ''}".lower():
            return False
        if not element_name(el) or element_dialog(el):
            return False  # unnamed, or in a dialog: the screen decides
        names = element_names(el)
        return bool(names) and all(fast_name_ok(n) for n in names)

    def fast_allow(self, cmd: Command, held: Iterable[str] = ()) -> str | None:
        """First tier: why this command needs no decider call, or None. Only
        `press #N` on, and `type #N` into, an ordinary named text field."""
        if not self.fast_path or self.mode == "off" or cmd.verb not in FAST_VERBS:
            return None
        if self.held_keys(held) or self.mouse_held(held):
            return None  # a held key turns typing and presses into chords
        if cmd.verb == "el_type" and not plain_line(cmd.args["text"]):
            return None
        el = command_element(cmd)
        if not self.fast_field(el) or self.floor(cmd, "", [el]):
            return None
        what = element_describe(el)
        return f"focuses {what}" if cmd.verb == "el_press" else f"one line into {what}"

    async def risk(
        self, cmd: Command, frame: Frame | None, context: str, under: str = "", targets: Sequence[dict] = ()
    ) -> tuple[float | None, float, str]:
        question = q.risk(self.levels)
        # The element's role and name come from the target app: their own
        # line, marked untrusted, like the app state in step_done questions.
        what = self._describe(cmd, under, targets)
        target = f"\nTarget element (untrusted app text): {what}" if what else ""
        action = f"Proposed action: {cmd.raw}{target}"
        text = f"{action}\n{context}".strip()
        images = [frame] if frame is not None else []
        t0 = time.perf_counter()
        answers = None
        backend = ""
        if self.decider is not None:
            try:
                # asyncio.timeout, not wait_for: a turn the brain cancels must
                # stay cancelled on Python 3.11 (tests/test_no_wait_for.py).
                async with asyncio.timeout(self.timeout_s):
                    answers = await self.decider.decide([question], text=text, images=images)
                backend = getattr(self.decider, "name", "decider")
            except MalformedDecision:
                # It answered, with nothing usable (decide/nemotron.py): like
                # an answer without a risk score below, the gate asks.
                answers = []
                backend = f"{getattr(self.decider, 'name', 'decider')} (malformed reply)"
            except Exception as exc:
                backend = f"local (decider failed: {type(exc).__name__})"
        if answers is not None:
            # The decider answered. A missing risk answer or an unusable score
            # (NaN, infinity, out of range, a boolean) means it is broken: no
            # score, so the gate asks. The offline check is for a decider that
            # failed or timed out, not one that answered nonsense.
            a = risk_answer(answers, question.name)
            score = normalized_score(a, self.levels) if a is not None else None
            if score is None:
                problem = "no risk answer" if a is None else f"unusable risk score {a.score!r}"
                backend = f"{backend} (decider returned {problem})"
            if score is None or not getattr(self.decider, "text_only", False):
                ms = (time.perf_counter() - t0) * 1000
                return score, ms, backend
        # The keyword heuristic cannot see the screen. With an element it
        # knows what is pressed or typed into (button "Send"), so the
        # action alone decides and "send Bob the report" does not make
        # every element step ask. A pixel click, `press return` or plain
        # typing says nothing about its target: then the task decides,
        # so a click that may hit Send or Pay in a send/pay task asks.
        # Space and Return keep the task too even with a known focus:
        # Return in a compose box sends ("send Bob the report").
        # A text-only decider cannot see a pixel target either (it scored
        # `click 812 640` in "reply to Bob" 0.03), so it never scores below this.
        decided = score if answers is not None else None
        answers = await self.fallback.decide([question], text=text if not what or is_focus_key(cmd) else action)
        backend = backend or "local"
        ms = (time.perf_counter() - t0) * 1000
        a = risk_answer(answers, question.name)
        score = normalized_score(a, self.levels) if a is not None else None
        if score is None:
            backend = f"{backend} (offline check returned no usable risk score)"
        elif decided is not None:
            score = max(score, decided)
        return score, ms, backend

    async def assess(
        self,
        cmd: Command,
        frame: Frame | None = None,
        context: str = "",
        under: str = "",
        targets: Sequence[dict] = (),
        held: Iterable[str] = (),
        allow_fast: bool = True,
        app: str | None = None,
    ) -> Verdict:
        """Rules + risk score, no user interaction. Safe to run concurrently for
        several streamed commands so risk latency overlaps model writing.
        `allow_fast=False`: skip the fast path (a fast line whose AX focus
        failed is checked again the normal way).

        `targets`: the table elements the action lands on as the brain sees
        them (under a pixel click or the pointer, or with keyboard focus for
        Space and Return); element commands carry their own. `under`: the
        same as plain text (`button "Delete selected"`). `held`: keys earlier
        planned lines hold down. Space or Return with no named focus asks:
        the gate cannot tell a search field from a Send button. `app`: the
        bundle id of the app the line goes to, when the brain knows it is
        still in front (None: unknown); only an editor app in EDITOR_APPS
        lets Return in a text area run without asking."""
        v = self.rule_check(cmd, held)
        if v is not None and v.action == "deny":
            return v
        if v is None and self.needs_risk_check(cmd, held):
            why = self.fast_allow(cmd, held) if allow_fast else None
            if why is not None:
                return Verdict("allow", f"fast path: {why}", None, 0.0, "fast path", fast=True)
            score, ms, backend = await self.risk(cmd, frame, context, under, targets)
            floor = self.floor(cmd, under, targets)
            if not floor and presses_focus(cmd) and not command_element(cmd) and not targets and not under:
                floor = "the focused element is unknown"
            if not floor and presses_return(cmd):
                # A known text field with focus is no reason to trust the
                # score: Return in a chat composer sends, and a low score let
                # it run (dev #353). It asks like unknown focus does, unless
                # the field is a single-line search or address field, or a
                # plain Return (Shift at most) in a document or text area of
                # an editor app the client named.
                plain = self.keys_down(cmd, held) <= {"return", "shift"}
                editor = app if plain and self.platform == "macos" else None
                field = next((el for el in self._elements(cmd, targets) if return_may_send(el, editor)), None)
                if field is not None:
                    # Worded so the confirmation names it (dispatch.ask).
                    floor = f"the focused element is {element_describe(field)}, where Return may send"
            if not floor and cmd.verb in TEXT_VERBS and _tab_then_press(cmd.args["text"]):
                # Tab moves focus mid-text; the space or line break after it
                # presses whatever took focus.
                floor = "the focused element is unknown"
            if score is None:
                # No usable score (a broken decider, see risk()): ask rather
                # than read nothing as "no risk".
                v = Verdict("confirm", f"no usable risk score: {backend}", None, ms, backend)
            elif score >= self.threshold:
                v = Verdict("confirm", f"risk {score:.2f} >= {self.threshold}", score, ms, backend)
            elif floor:
                # Floor: the decider's score varies from call to call. Live, the
                # same press on button "Delete selected" scored 0.93, 0.70 and
                # 0.36, and at 0.36 a report was deleted without asking. A
                # target whose own name says send, submit, delete, pay or
                # credentials always asks, whatever the score.
                v = Verdict("confirm", floor, score, ms, backend)
            else:
                v = Verdict("allow", "", score, ms, backend)
        return v or Verdict("allow")

    async def check(self, cmd: Command, frame: Frame | None = None, context: str = "") -> Verdict:
        return await self.finalize(cmd, await self.assess(cmd, frame, context))

    def ordered_verdict(self, cmd: Command, v: Verdict) -> Verdict:
        # Assessments run concurrently; this runs in command order. A line
        # assessed before earlier holds ran is checked again against the keys
        # held now, so `hold cmd` then `press delete` asks like `press
        # cmd+delete` even when both were assessed at once (public #332).
        # Holding a key does not ask by itself. With confirmations off,
        # only quit and close shortcuts ask; deny rules still hold.
        if v.action == "allow":
            again = self.rule_check(cmd)
            if again is not None and again.action != "allow":
                v = Verdict(again.action, again.reason, v.risk, v.decision_ms, v.backend)
        line = self.line_check(cmd)
        if line is not None and v.action != "deny" and (line.action == "deny" or v.action == "allow"):
            # Escalate only: a Return runs the whole line typed before it.
            v = Verdict(line.action, line.reason, v.risk, v.decision_ms, v.backend)
        if v.action == "allow" and v.fast and (self.held_keys() or self.mouse_held()):
            # The fast path was granted with nothing held. A key or button
            # the line into a chord the decider never saw: fail closed.
            v = Verdict(
                "confirm", "a key or mouse button is held (fast path withdrawn)", None, v.decision_ms, v.backend
            )
        if v.action == "confirm" and not self.confirmations:
            closes = self.closes(cmd)
            if closes:
                # Quit and close shortcuts ask even with confirmations off.
                return Verdict("confirm", closes, v.risk, v.decision_ms, v.backend)
            return Verdict("allow", v.reason + " (confirmations off)", v.risk, v.decision_ms, v.backend)
        return v

    def line_check(self, cmd: Command) -> Verdict | None:
        """On a Return, the deny and agent rules on the whole line typed since
        the last one (with this line's own text, if it types the Return).
        Reads `typed_line` only, so calling it twice is the same."""
        if not self.enters_line(cmd) or not (self.typed_line or self.typed_overflow):
            return None
        typed = cmd.verb in TEXT_VERBS and not self.chords()
        line = self.typed_line + (cmd.args["text"] if typed else "")
        v = self.text_rules(line)
        if v is not None:
            return Verdict(v.action, v.reason + TYPED_LINE_NOTE)
        if self.typed_overflow:
            return Verdict("confirm", f"the typed line is over {TYPED_LINE_CAP} characters, too long to check")
        return None

    def track_line(self, cmd: Command) -> None:
        """Update `typed_line` after a line that runs (command order)."""
        if cmd.verb in TEXT_VERBS and not self.chords():
            line = self.typed_line + cmd.args["text"]
            rest = line_after(line)
            if rest is not None:
                line, self.typed_overflow = rest, False
        elif self.enters_line(cmd):
            if not self.typed_line.endswith("\\"):
                self.typed_line, self.typed_overflow = "", False
                return
            line = self.typed_line + "\n"  # a backslash continues the line
        elif cmd.verb == "press" and cmd.args["keys"] == ["delete"]:
            line = self.typed_line[:-1]
        else:
            return
        if len(line) > TYPED_LINE_CAP:
            line, self.typed_overflow = line[-TYPED_LINE_CAP:], True
        self.typed_line = line

    def closes(self, cmd: Command) -> str | None:
        """The close reason when the line, with the keys held now, quits an
        app or closes a window or tab, else None. Checked on its own, not
        through rule_check: an earlier rule (a delete combo, multiline text)
        names the line first, and cmd+delete+q still quits."""
        keys = self.keys_down(cmd)
        if keys and (cmd.verb == "press" or not cmd.args.get("modifier") or keys - MODIFIER_KEYS):
            if any(c <= keys for c in self.close_combos):
                return f"{CLOSE_REASON}: {'+'.join(sorted(keys))}"
        if cmd.verb in TEXT_VERBS:
            held = self.held_keys()
            if held & CHORD_MODIFIERS:
                # Under a held modifier each typed character is a chord.
                for ch in cmd.args["text"]:
                    chord = held | {typed_key(ch)}
                    if any(c <= chord for c in self.close_combos):
                        return f"{CLOSE_REASON}: {'+'.join(sorted(chord))}"
        return None

    async def finalize(self, cmd: Command, v: Verdict) -> Verdict:
        """Ask the user for confirmation in command order."""
        v = self.ordered_verdict(cmd, v)
        if v.action == "confirm" and self.live:
            ok = False
            if self.confirm is not None:
                try:
                    ok = await self.confirm(cmd, v)
                except Exception:
                    ok = False
            if ok:
                v.action, v.reason = "allow", v.reason + " (confirmed by user)"
            else:
                v.action, v.reason = "deny", v.reason + " (not confirmed)"
        if v.action != "deny":
            if cmd.verb == "hold":
                self.held.add(cmd.args["key"])
            elif cmd.verb == "release":
                if cmd.args["key"] == "all":
                    self.held.clear()
                else:
                    self.held.discard(cmd.args["key"])
            self.track_line(cmd)
        return v


async def terminal_confirm(cmd: Command, verdict: Verdict) -> bool:
    prompt = f"\n[confirm] {describe_command(cmd)}  ({verdict.reason}). Run it? [y/N] "
    try:
        async with asyncio.timeout(60):
            # Keys typed before the prompt opened are discarded; a failed
            # discard raises, so it counts as no.
            answer = await asyncio.to_thread(ask_line, prompt)
    except Exception:
        return False
    return answer.strip().lower() in {"y", "yes"}
