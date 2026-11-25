export default function Post({ params }: { params: { id: string } }) {
  return <main>{params.id}</main>;
}
