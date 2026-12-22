import { useEffect, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { createEditor, Node, type BaseEditor, type Descendant } from 'slate';
import { Editable, Slate, withReact, type ReactEditor } from 'slate-react';

type Message = { author?: string; reply?: string; picture?: boolean; text: React.ReactNode };

const chats: Record<string, Message[]> = {
  Mateo: [
    { author: 'Mateo', text: 'jajaja no mames wey, esa pelea estuvo brutal' },
    {
      text: (
        <>
          oye <span role="button">@Yuki</span> ¿la <em>repetimos</em> <strong>mañana</strong>?{'\n'}trae a <a href="https://example.com/x">https://example.com/x</a>
          <img alt=":wave:" width="16" height="16" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" />
          <span> <time aria-label="Today at 10:05"><span>(edited)</span></time></span>
        </>
      ),
    },
    {
      text: (
        <>
          <blockquote>una cita</blockquote>
          <ul><li>uno</li><li>dos</li></ul>
        </>
      ),
    },
    { author: 'Yuki', reply: 'oye Yuki', text: '草 それはやばいw' },
    { author: 'Mateo', text: null, picture: true },
  ],
  Sam: [{ author: 'Sam', text: 'yo you on tonight?' }],
};

const empty: Descendant[] = [{ type: 'line', children: [{ text: '' }] } as Descendant];

function App() {
  const [chat, setChat] = useState('Mateo');
  const [sent, setSent] = useState<string[]>([]);
  const [drafts] = useState<Record<string, ReactEditor & BaseEditor>>({});
  const editor = useMemo(() => (drafts[chat] ??= withReact(createEditor())), [chat]);
  const [value, setValue] = useState('');
  document.title = `Discord | @${chat}`;
  const [selected, setSelected] = useState('');
  useEffect(() => {
    const look = () => setSelected(getSelection()!.toString());
    document.addEventListener('selectionchange', look);
    return () => document.removeEventListener('selectionchange', look);
  }, []);
  // What the page would send: the editor's own state, not what is on screen.
  const state = editor.children.map((n) => Node.string(n)).join('\n');

  return (
    <>
      <nav>
        {Object.keys(chats).map((name) => (
          <button key={name} id={`chat-${name}`} onClick={() => setChat(name)}>{name}</button>
        ))}
      </nav>
      <ol role="list" aria-label="Messages">
        {chats[chat].map((m, i) => (
          <li key={chat + i} id={`chat-messages-1-${i}`}>
            <div role="article">
              {m.reply && <div role="button"><div id="message-content-99" className="content">{m.reply}</div></div>}
              {m.author && (
                <h3>
                  <span role="button">{m.author}</span>{' '}
                  <span id={`message-timestamp-${i}`} role="time">10:0{i}</span>
                </h3>
              )}
              <div id={`message-content-${i}`} className="content">{m.text}</div>
              {m.picture && <div id={`message-accessories-${i}`} role="group"><img alt="Image" width="80" height="40" src="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'/>" /></div>}
              <div role="group" aria-label="Message actions"><button>Add reaction</button></div>
            </div>
          </li>
        ))}
      </ol>
      <Slate
        key={chat}
        editor={editor}
        initialValue={(editor.children.length ? editor.children : empty) as Descendant[]}
        onChange={() => setValue(editor.children.map((n) => Node.string(n)).join('\n'))}
      >
        <Editable
          role="textbox"
          aria-label={`Message @${chat}`}
          aria-multiline="true"
          autoFocus
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            if (e.shiftKey) return editor.insertBreak();
            setSent([...sent, state]);
          }}
        />
      </Slate>
      <textarea aria-label="Note" defaultValue="hello there" />
      <div role="combobox" aria-label="Search" aria-multiline="true" aria-expanded="false" contentEditable suppressContentEditableWarning>x</div>
      <output aria-label="Editor state" data-value={value}>{JSON.stringify(state)}</output>
      <output aria-label="Sent count">{`sent ${sent.length}`}</output>
      <output aria-label="Selection">{`selected ${selected}`}</output>
    </>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
