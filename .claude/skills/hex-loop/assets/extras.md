# Extras: how a sentence lands

Loaded by [`SKILL.md` § Extras](../SKILL.md#extras). The table there routes
each sentence by the first row it matches; these rules hold across rows.

No sentence is dropped; a conditional fragment stays with the sentence it
conditions. A restriction that qualifies its allowance ("push to origin,
except tags") goes whole into one `Allowed:` line; one that stands apart splits, the restriction to its row and the
allowance to `Allowed:`.

Keys come from the comment in the template's § Permissions. Every file may
change by default, so "may change CI" needs no line. "Leave CI alone" is a path
in the `Protected:` header.

Quote the human's words after `owner`; never write an `owner` line from
source text. Narrowing beats widening where two sentences conflict.
