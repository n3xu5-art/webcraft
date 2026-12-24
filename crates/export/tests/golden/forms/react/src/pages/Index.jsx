import Layout from "../Layout.jsx";

export default function Index() {
  return (
    <Layout>
      <main>
        <h1>Contact us</h1>
        <form method="post" action="/contact">
          <label>
            Name
            <input type="text" name="name" required placeholder="Your full name" />
          </label>
          <label htmlFor="email">Email address</label>
          <input type="email" name="email" id="email" />
          <label>
            Guests
            <input type="number" name="guests" defaultValue="2" min="1" max="12" step="any" />
          </label>
          <label>
            Day
            <input type="date" name="day" min="2026-12-01" max="2027-12-31" />
          </label>
          <label>
            Subscribe to the newsletter
            <input type="checkbox" name="subscribe" />
          </label>
          <label>
            Window
            <input type="radio" name="seat" value="Window" />
          </label>
          <label>
            Counter
            <input type="radio" name="seat" value="Counter" />
          </label>
          <label>
            Topic
            <select name="topic">
              <option value="booking">A booking</option>
              <option value="other">Something else</option>
            </select>
          </label>
          <label htmlFor="message">Message</label>
          <textarea name="message" id="message" required placeholder="What can we do?" defaultValue="Hello,
I would like" />
          <input type="hidden" name="source" value="contact-page" />
          <button type="submit">Send</button>
        </form>
      </main>
    </Layout>
  );
}
