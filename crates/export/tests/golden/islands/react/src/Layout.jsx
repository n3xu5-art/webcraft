import Top from "./components/Top.jsx";

export default function Layout({ children }) {
  return (
    <>
      <Top />
      {children}
    </>
  );
}
