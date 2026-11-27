import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import { installSyntheticMic } from './synthetic-mic';
import '@mediaservo/ui/tokens.css';
import '@mediaservo/react/react.css';
import '@mediaservo/talk-ui/talk-ui.css';

// Ordering matters: the shim must be in place before ChannelSession mounts,
// because the session reads navigator.mediaDevices eagerly on mount.
if (new URLSearchParams(window.location.search).get('fake') === '1') {
  installSyntheticMic();
}

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);