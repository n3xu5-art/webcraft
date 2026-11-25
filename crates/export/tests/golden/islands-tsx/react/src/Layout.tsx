import type { ReactNode } from "react";
import Top from "./components/Top.tsx";

export default function Layout({ children }: { children?: ReactNode }) {
  return (
    <>
      <Top />
      {children}
    </>
  );
}
