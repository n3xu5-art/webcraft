export default function SiteHeader() {
  return (
    <header className="flex flex-col items-start gap-3 p-4 bg-[#1d2a3a] text-[#ffffff] wide:justify-between wide:items-center wide:py-4 wide:px-8 wide:flex-row">
      <nav>
        <ul className="flex flex-col gap-2 wide:gap-6 wide:flex-row">
          <li>
            <a href="index.html">Home</a>
          </li>
          <li>
            <a href="about.html">About</a>
          </li>
        </ul>
      </nav>
    </header>
  );
}
