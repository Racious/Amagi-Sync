import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// Tauri 開發時固定使用 1420 埠（與 tauri.conf.json 的 devUrl 一致）
export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: "127.0.0.1" },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
});
