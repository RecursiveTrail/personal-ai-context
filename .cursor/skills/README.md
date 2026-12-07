# Paiku agent skills

Project skills for the native Paiku rewrite. Invoke with `/skill-name` or by asking the agent to act as that role.

| Skill | Use for |
|-------|---------|
| [`paiku-owner`](paiku-owner/SKILL.md) | Suggest what to build next; write requirements; hand off |
| [`paiku-dev`](paiku-dev/SKILL.md) | Implement from a requirements doc |
| [`paiku-qa`](paiku-qa/SKILL.md) | Verify acceptance; launch/regression smoke; PASS/FAIL |
| [`paiku-pm`](paiku-pm/SKILL.md) | Feature/UX parity gate vs inventory |

```text
paiku-owner  →  requirements.md  →  paiku-dev  →  paiku-qa  →  (paiku-pm if inventory)
```
