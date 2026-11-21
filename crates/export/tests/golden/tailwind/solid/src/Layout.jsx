import SiteHeader from "./components/SiteHeader.jsx";

export default function Layout(props) {
  return (
    <>
      <SiteHeader />
      {props.children}
    </>
  );
}
