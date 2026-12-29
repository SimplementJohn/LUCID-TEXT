# Guardrails: what must never happen to a user's text

Rules for every change, by people and by agents. If a rule here and a habit elsewhere disagree, this file wins.

People trust an editor with the only copy of what they wrote. Speed and looks come after that.

## Saving

1. A save is complete or it did not happen. The new text goes to a file beside the old one, is written through to the disk, and then takes its place in one step. Where the folder does not allow that, a copy exists until the new content is complete.
2. Before writing, look whether the file is still what we read. If another program changed or removed it, ask: save as, keep mine, reload. Never overwrite it in silence.
3. The encoding, the byte order mark and the line endings stay as they were, unless the user changes them. A file with mixed line endings keeps them until the user chooses one.
4. A character that the encoding does not have stops the save and is named. It never becomes a `?`.
5. A file keeps its permissions, and a link stays a link.
6. A tab counts as saved only for the version that was written. What was typed meanwhile is still unsaved.
7. `Ctrl+S` saves at once, without a question, unless one of the rules above would be broken.
8. An error is shown, in words, with a way out. It is never only in a log.
9. Automatic saving has a button that turns it off, and keeps every rule above. Where a save would have to ask, it writes nothing and says so.

## Closing, crashing, updating

1. With kept tabs, a text that was never saved comes back at the next start, also after a crash. At most the last moments are lost. The program does not end while a file is being written.
2. With "Do not keep tabs", closing asks before the changes of a file are lost. A text that never had a file goes without a question, and the hint of the button says so. With automatic saving, it is a draft by then: a file in our folder, found again in the menu.
3. With "Do not keep tabs" and without automatic saving, nothing is remembered: no text, no name of a file, no list of recent files. What was kept before is erased when it is turned on. The lists that the system itself keeps are not ours.
4. The program never restarts by itself. An update waits for the next start, or for the button of its strip: somebody may be writing. Then the tabs come back, and with "Do not keep tabs" every unsaved text is asked about.
5. A list of tabs that cannot be read is set aside, never written over.
6. A draft is deleted only when its text has another place, or is empty. Never because it is old.

## Showing

1. What is shown is what is in the file. A file that is not text is shown as bytes, and cannot be saved as text.
2. The typing effect is only a drawing: a character is in the text as soon as its key is pressed. Without animations in the system, or with the effect turned off, nothing moves.
3. The preview changes only the block that the user writes in, or the box of the task that the user clicks. Each change is in the text at once, and can be undone.
4. No work of one frame depends on the length of the file. Reading, saving, colouring and the preview run in the background.

## Network

1. The only connection is the check for updates, to GitHub. The Help menu turns it off.
2. No telemetry, no statistics, no crash report that is sent.
3. No remote picture in the preview: it would tell somebody that the text was opened.
4. An update without a valid signature of this project is never installed.

## The computer of the user

1. Everything is for the current user, without administrator rights.
2. LUCID TEXT is offered for text files. What opens a file is never changed unless the user chooses it.
3. Uninstalling asks first, removes what installing wrote, and nothing else. Texts and settings stay.

## Never

- Write a text of the user, or a part of one, to a log or an error message.
- Add a control that does nothing, or a menu nobody asked for. The menus are File, Edit, View and Help.
- Block the thread of the interface.
- Put real data in code, tests or screenshots: no name, address, path or text of yours. Use `--demo`.

## Testing

- Tests write in temporary folders only, never in the folder of the user's own settings.
- A test that writes to the registry uses a made-up key and removes it, also when it fails.
- A change to saving comes with a test of what happens when it fails halfway.
