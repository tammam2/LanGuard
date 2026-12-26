/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        surface: {
          950: "#090c12",
          900: "#0e131c",
          800: "#151c28",
          700: "#1e2838",
          600: "#2b374d"
        }
      }
    }
  },
  plugins: []
};
