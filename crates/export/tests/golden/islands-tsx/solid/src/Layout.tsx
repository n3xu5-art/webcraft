import type { JSX } from "@solidjs/web";
import Top from "./components/Top.tsx";

export default function Layout(props: { children?: JSX.Element }) {
  return (
    <>
      <Top />
      {props.children}
    </>
  );
}
