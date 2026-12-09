# p-writing-skill

Use when writing or editing an agent skill (a Paiku pack skill `skills/<slug>/SKILL.md`, `.cursor/skills/*/SKILL.md`, `~/.claude/skills`, or similar).

A skill is short, actionable Markdown an agent can follow without asking questions.

## Rules

- **One skill, one job.** If you need "and" to describe it, split it.
- **Lead with the trigger.** First line says *when* to use it ("Use when …"), so agents pick it at the right moment.
- **Concrete steps over vague advice.** Numbered steps with exact commands, paths, and file names.
- **Examples when they clarify intent.** One good example beats a paragraph of explanation.
- **State hard constraints explicitly.** "Never …" / "Always …" lines for things that break if ignored.
- **Keep it short.** Aim for under ~60 lines. Put supporting detail in co-located `kb/` files instead of bloating `SKILL.md`.
- **No history or rationale essays.** Say what to do, not how the rule came about.

## Template

```markdown
# <skill-name>

Use when <trigger situation>.

## Steps

1. <first concrete action>
2. <next action, with exact command or path>
3. <how to verify it worked>

## Rules

- Never <thing that breaks>.
- Always <thing that must happen>.

## Example

<short input → output example>
```

## Before saving

- Name is lowercase-kebab and says what it does (`p-…` prefix is reserved for Paiku defaults).
- An agent reading only `SKILL.md` (plus `kb/` if needed) can do the job.
- Remove anything the agent would do correctly anyway.
