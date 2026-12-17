import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import HudOverlay from './lib/components/HudOverlay.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Could not locate #app mount element');
}

const params = new URLSearchParams(window.location.search);
const isHudView = params.get('view') === 'hud';

mount(isHudView ? HudOverlay : App, { target });
