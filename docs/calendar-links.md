# Google Calendar and others in the taskbar calendar

The calendar under the taskbar clock can show the events of Google Calendar, Outlook, iCloud and any other calendar that
has an iCal link. A day with events gets the same dot as one with reminders; click it to see them under the month.

1. Get the link. In Google Calendar on the web: **Settings**, pick your calendar on the left, **Integrate calendar**, copy
   **Secret address in iCal format**. Outlook and iCloud call it a published or public calendar (a `webcal://` link works).
2. Right-click the taskbar, open its settings, **Clock**, **Add a calendar by its iCal link**, paste it, press Enter.

Add as many calendars as you like. **Delete** takes one out again; nothing happens to the calendar itself.

- The events stand with the reminders: with **Hide reminders in calendar** on, they are hidden too.
- Events are only shown. WinRust does not sign in and cannot add, change or remove any.
- The calendars are read when the flyout opens, if the last time was more than 15 minutes ago. Google itself can take
  hours to put a change into the iCal file. When a calendar cannot be read, its last events stay until WinRust restarts.
- Events from about a year back to two years ahead are shown.
- Whoever has the secret link can read the calendar. WinRust keeps it encrypted for your Windows user in
  `%LOCALAPPDATA%\WinRust\calendars.bin`, sends it only to the calendar's own server and does not show it again. If it got
  into wrong hands, reset it on the page where you copied it.
