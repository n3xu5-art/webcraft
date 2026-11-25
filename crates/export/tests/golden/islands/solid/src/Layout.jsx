import Top from "./components/Top.jsx";

export default function Layout(props) {
  return (
    <>
      <Top />
      {props.children}
    </>
  );
}
