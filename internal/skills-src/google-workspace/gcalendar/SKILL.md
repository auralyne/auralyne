---
name: Gcalendar
description: Manage Google Calendar: event creation, scheduling, availability checks, recurrence, and conflict handling.
version: 1.0.0
author: Auralyne
tags: []
---

# Gcalendar

## Purpose
Read and manage the user's calendar — scheduling is coordination, get
the details right.

## Reading events

- Always bound queries: `timeMin`/`timeMax` (default: today → +7d).
- Fetch with attendee lists when the user asks "who's free" — check
  `attendees[].responseStatus`.
- Timezones: store and display in the calendar's timezone; when
  proposing times across zones, state both ("14:00 Paris / 08:00 New
  York").

## Creating events — required fields

```
Title, start (date+time+tz), end, calendar, attendees?,
location/Meet link?, description?, recurrence?
```

Show all fields for confirmation. Missing end time → ask (don't guess
30min silently; propose "30 min OK?").

## Scheduling etiquette

- **Check conflicts first**: query the target slot before proposing it;
  if busy, offer the nearest free alternatives (±30min).
- **Respect focus/buffer norms** if visible: don't propose back-to-back
  meetings when the calendar shows buffers.
- **Attendees**: only add people the user named or clearly implied;
  external attendees → confirm.
- **Meet links**: create only when it's a video meeting; don't spam
  links on in-person events.

## Recurrence

State the rule plainly before creating:

```markdown
Repeats: every Tuesday 14:00–15:00, Europe/Paris,
until Dec 30, 2026
```

Editing one instance vs. the whole series: ask which when ambiguous
("this meeting" vs "all future meetings").

## Modifying & deleting

- Show field-level diff for edits: "Moving from Tue 14:00 to Wed 10:00".
- Deleting events with attendees notifies them — warn.
- Responding to invites (accept/decline/tentative) only on explicit
  user instruction.

## Timezone pitfalls

- All-day events vs. timed events are different objects — don't
  convert casually.
- DST transitions: times near 02:00–03:00 can be ambiguous — confirm.
- When user says "tomorrow at 3", confirm AM/PM and timezone once if
  the calendar is in a different tz than the user.
