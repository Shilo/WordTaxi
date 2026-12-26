# What WordTaxi costs while it runs

WordTaxi waits in the tray all day, so it should cost nothing that anyone notices. This page says what it costs, how that was measured, what keeps it that way, and what was tried and left out.

## Before and after

0.4.0 against 0.6.0, side by side on the same PC (Intel i7-13700K, Windows 11), with `scripts/measure.ps1`. Everything the app started is counted, web pages included.

| | 0.4.0 | 0.6.0 |
| --- | --- | --- |
| Memory of its own, waiting | 71 MB | 2.1 MB |
| Memory asked for (commit), waiting | 149 MB | 2.9 MB |
| Graphics memory, waiting | 11 to 22 MB | 0 |
| Processor, waiting | 0.2% of one core or more | 0.01% |
| Wake-ups, waiting | 24 or more each second | 4 |
| Threads, waiting | about 200 | 7 |
| Processor time to start | 2.4 s | 0.1 s |
| Local model, memory of its own | 1134 MB | 266 MB |
| Local model, all of its memory | 2.3 GB | 1.5 GB, of which 1.2 GB is the model's file |

Other programs kept this PC 71 to 100% busy in every measurement. Memory doesn't depend on that. Processor time and wake-ups do, so compare only numbers that were taken at the same time.

The same PC in daily use, with the local model and "everywhere" on, a few minutes after each version was started. 0.4.0 had loaded the model by itself, 0.6.0 waits for the first translation:

| | 0.4.0 | 0.6.0 |
| --- | --- | --- |
| Memory of its own | 1078 MB | 2.1 MB |
| Graphics memory | 34 MB | 0 |
| Processor | 0.53% of one core | 0.01 to 0.03% |
| Wake-ups each second | 104 | 5 to 15 |
| Processes | 9 | 1 |

With the bubble's page loaded:

| | Awake | Asleep |
| --- | --- | --- |
| Memory of its own | 76 MB | 15 MB |
| Processor | 0.47% of one core | 0.01% |
| Wake-ups each second | 35 | 5 |

Asleep it still holds 27 MB of graphics memory and 156 MB of commit. Loading it takes about half a second and 2 seconds of processor time, waking it up about 0.03 seconds.

## What changed for the user, and the downside

Most of the old cost was one thing: the bubble's web page was always loaded.

| Area | 0.4.0 | 0.6.0 | Downside |
| --- | --- | --- | --- |
| Waiting in the tray | The page is always there | No page | It has to load again after 30 minutes without use |
| Bubble | Always ready | Loads when a chat app comes to the front, sleeps after 10 seconds | About 0.5 s to load, 0.03 s to wake up. In other apps, with "everywhere" on, the 0.5 s can be noticed |
| A chat app in front | Costs the same as waiting | 15 MB, and 27 MB of graphics memory | More than in the tray, so that the bubble comes quickly |
| Closed bubble | The animation could go on, for 12% of a core | Empty | None found |
| Local model | 2.3 GB | 1.5 GB, at the same speed | A text of over 900 bytes makes it load again, with about 390 MB more until it leaves |
| Start of the model | Could load before it was needed | Loads for a translation | The first translation waits for it: 3.7 s in all in the test |
| Mouse | A message for every move | Clicks only, while the mouse rests | If a mouse button is still down when Ctrl or Shift goes down, that tap may not count |
| Taxi on | Asked the chat app more often | Asks once the mouse rested for 0.3 s, then at most 12 times a second | None found |
| Taxi off | | Nothing is asked about what is under the mouse | None |
| Both shortcuts off (since 0.5.0) | | Keys are not watched, the taxi still works | After a pause, it can take the taxi 0.5 s longer to notice typing |
| No app, or everything off | Looked twice a second | Neither keys nor mouse, no processor time that can be measured | None found |

With real keys, the first sign of the bubble came after 77 and 277 ms. The test allows 300. That was in a page like Discord's in Edge and in a window like Gajim's, not in Discord itself.

## What keeps it light

- **The bubble is a web page, and that is most of the weight.** So it exists only while someone may need it (`page.rs`): it is loaded when an app from the list comes to the front, or at the first tap or a hold elsewhere. It sleeps 10 seconds after the last bubble, and is gone 30 minutes after it was last needed.
- **A closed bubble is empty.** Its animation used to go on out of sight, for 12% of a core.
- **The settings window** is made when it opens and gone when it closes.
- **The local model starts for a translation, not before,** and leaves after 10 minutes without one (`translate/local.rs`). It gets a small room for texts of up to 900 bytes, which fits all languages, and a large one only for longer texts. It keeps nothing about earlier messages.
- **The main loop waits for Windows** and only looks for itself every half second. It looks more often while something is on the screen or someone uses a chat app.
- **Mouse moves:** Windows sends a message for each one, thousands in a second with some mice. In a chat app they are asked for only while the mouse rests, to hear clicks and the wheel. The moment Ctrl or Shift goes down, they are asked for again.
- **Asking a chat app what it shows** costs that app something too. So it happens when the mouse rests or the text can have changed, not all the time.
- **The clipboard** can hold huge things. Its size is checked before anything is copied.

## What runs in each case

"Your app" is one from the list under **Works in**.

| In front | Settings | Keys | Clicks and mouse | Bubble's page | Taxi |
| --- | --- | --- | --- | --- | --- |
| Anything | No app on the list and not everywhere, or everything off | Not watched | Not watched | Not loaded | Off |
| Another app | Not everywhere | Not watched | Not watched | Sleeps, then freed | Off |
| Another app | Everywhere | Watched | From the first tap, after typing, or with a bubble | Loaded at the first tap | Off |
| Your app | Shortcut on Ctrl or Shift | Watched | Clicks, while the mouse rests | Loaded | Follows the setting |
| Your app | Shortcut on other keys, or both off and the taxi on | Not watched, Windows reports the shortcut | Clicks, while the mouse rests | Loaded | Follows the setting |
| Your app | Both shortcuts on, taxi off | As above | As above. Not at all if two different shortcuts are on other keys | Loaded | Nothing is asked about what is under the mouse |

- **With no app or everything off,** only a change in the settings matters, so it looks only every 10 seconds. That costs no processor time that can be measured, where it was 0.03% of a core and 4 wake-ups each second before.
- **With the taxi on,** it looks where the mouse is every 45 ms while the mouse moves, which costs the chat app nothing. It asks the chat app only once the mouse has rested for 0.3 seconds, and then at most 12 times a second whether the text is still there. After 5 minutes without any input it stops.
- **Moving the mouse over a chat** cost 1.2% of a core with the shortcuts on Ctrl, and 0.0% with only the taxi, at about 650 moves a second. `tests/live.rs` measures that in a chat page in Edge.
- **A window where nothing can be asked** is examined once, not again and again.

## Tried and left out

| | Why |
| --- | --- |
| 4 threads for the model instead of 8 | 20% less processor time, but 1.5 times slower |
| Compressing the model's notes (q8 KV cache) | Not tried, because it can make translations worse |
| A smaller program file (LTO, no symbols) | 17.2 instead of 19.8 MB, but the same memory and speed, and a build of over 10 minutes |
| Turning off the updates of WebView2's parts | No gain |
| Putting a minimized settings window to sleep | It already costs next to nothing |
| Asking Windows for clicks that were missed | It takes the answer away from other programs |

## Still open

- Reviewers didn't agree about the large room for long texts. It holds about 390 MB more until the model leaves. It could go back to the small room sooner, at the cost of loading the model again.
- Each Claude translation makes a new connection. Keeping one would save an estimated 50 to 300 ms per message. Not measured.
- If a mouse button is still down when Ctrl or Shift goes down, that first tap may not count.
- Not measured: Discord itself while the mouse moves, and the first load of the model after the PC was started.

## Measuring it again

`pwsh scripts/measure.ps1 -Name wordtaxi -Seconds 30`, with the app waiting and nothing else running if possible. The start of the script says what each column means. To compare two versions, give each its own `WORDTAXI_FOLDER` and `WEBVIEW2_USER_DATA_FOLDER`, and measure them at the same time.
