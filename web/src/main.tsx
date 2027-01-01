import {StrictMode} from 'react';
import {createRoot} from 'react-dom/client';
import {BrowserRouter} from 'react-router-dom';
import {startWorker} from './device/push';
import {App} from './shell/App';
import {followKeyboard} from './shell/viewport';
import {startDownloads} from './ui/save';
import './styles/theme.css';
import './styles/app.css';

followKeyboard();
startWorker();
startDownloads();
createRoot(document.getElementById('root')!).render(<StrictMode><BrowserRouter><App /></BrowserRouter></StrictMode>);
