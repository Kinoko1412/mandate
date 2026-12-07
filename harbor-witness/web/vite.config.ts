import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';
export default defineConfig({ plugins: [preact()], server: { port: 5188, host: '127.0.0.1' } });
