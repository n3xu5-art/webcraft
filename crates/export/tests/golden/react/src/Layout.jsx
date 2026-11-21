import SiteHeader from "./components/SiteHeader.jsx";

export default function Layout({ children }) {
  return (
    <>
      <SiteHeader />
      {children}
    </>
  );
}
